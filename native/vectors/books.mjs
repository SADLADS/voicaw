// Which file of a book today's app takes for its cover, and how it reads zips and links in books, for client/src/book: node native/vectors/books.mjs
import { createRequire } from 'node:module';
import { writeFileSync } from 'node:fs';
import { load } from './app.mjs';

const { JSDOM } = createRequire(new URL('../../client/package.json', import.meta.url))('jsdom');
globalThis.DOMParser = new JSDOM('').window.DOMParser;
const app = await load(['utils/zip', 'services/epub/epubPackage', 'test/epubFixture', 'test/zipFixture']);
const { epub, xhtml, zip, PNG } = app;
const base64 = (bytes) => Buffer.from(bytes).toString('base64');
const bytesOf = async (blob) => new Uint8Array(await blob.arrayBuffer());

// ---- books
const files = { 'one.xhtml': xhtml('<p>1</p>'), 'images/c.png': PNG };
const page = (body, more = {}) => ({ files: { 'cover.xhtml': body, 'images/c.png': PNG, ...more }, spine: ['a'] });
const container = (path) => `<?xml version="1.0"?><container><rootfiles><rootfile full-path="${path}"/></rootfiles></container>`;
const opf = (inside, more = '') => `<package>${more}<metadata/><manifest>${inside}</manifest><spine><itemref idref="a"/></spine></package>`;
const book = (package_, more = {}) => zip({ mimetype: 'x', 'META-INF/container.xml': container('book.opf'), 'book.opf': package_, 'c.png': PNG, 'a.xhtml': xhtml(''), ...more });
const books = {
  'one with none': await epub({ files, spine: ['a'] }),
  'one that says': await epub({ files, properties: { 'images/c.png': 'svg cover-image' }, spine: ['a'] }),
  'one of before, by id': await epub({ files, ids: { 'images/c.png': 'cov' }, metadata: '<meta name="cover" content="cov"/>', spine: ['a'] }),
  'one of before, by name': await epub({ files, metadata: '<meta name="cover" content="c.png"/>', spine: ['a'] }),
  'one that says nothing': await epub({ files, metadata: '<meta name="cover" content=""/>', spine: ['a'] }),
  'one that says it wrongly': await epub({ files, metadata: '<meta name="cover" content="gone"/>', spine: ['a'] }),
  'two that say, the first wins': await epub({ files, metadata: '<meta name="cover"/><meta name="cover" content="b"/>', spine: ['a'] }),
  'a first page': await epub(page(xhtml('<div><img src="images/c.png"/></div>'))),
  'a drawing on it': await epub(page(xhtml('<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"><image xlink:href="images/c.png"/></svg>'))),
  'a newer drawing on it': await epub(page(xhtml('<svg xmlns="http://www.w3.org/2000/svg"><image href="images/c.png"/></svg>'))),
  'pictures after a drawing': await epub(page(xhtml('<svg xmlns="http://www.w3.org/2000/svg"><image href="images/d.png"/></svg><img src="images/c.png"/>'), { 'images/d.png': PNG })),
  'the first that is there': await epub(page(xhtml('<img src="https://e.com/a.png"/><img src="gone.png"/><img alt=""/><img src="images/c.png?x#y"/>'))),
  'a page that is not XML': await epub(page('<html><body><!-- <img src="images/d.png"> --><p>Oh<br><img alt="a > b" class=x src=images/c.png></body>', { 'images/d.png': PNG })),
  'one in single quotes': await epub(page("<html><p><IMG data-src='images/d.png' SRC='images/c.png'><br>", { 'images/d.png': PNG })),
  'names that are only alike': await epub(page('<html><p><imgs src="images/d.png"><img title="src=images/d.png" src="images/c.png"><br>', { 'images/d.png': PNG })),
  'unknown letters on it': await epub(page(xhtml('&nosuch;<img src="images/c.png"/>'))),
  'a page with a document type': await epub(page(`<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.1//EN" "http://www.w3.org/TR/xhtml11/DTD/xhtml11.dtd">${xhtml('<img src="images/c.png"/>').replace(/<\?.*\?>\n/, '')}`)),
  'letters of its own': await epub(page(`<!DOCTYPE html [<!ENTITY it "images/c.png">]>${xhtml('<img src="&it;"/>').replace(/<\?.*\?>\n/, '')}`)),
  'a first page that is no cover': await epub({ files: { 'first.xhtml': xhtml('<img src="images/c.png"/>'), 'images/c.png': PNG }, spine: ['a'] }),
  'a first page called so by its id': await epub({ files: { 'first.xhtml': xhtml('<img src="images/c.png"/>'), 'images/c.png': PNG }, ids: { 'first.xhtml': 'Cover' }, spine: ['Cover'] }),
  'other capital letters': await book(opf('<item id="a" href="A.XHTML"/><item id="b" href="C.PNG" properties="cover-image"/>')),
  'an encoded name': await book(opf('<item id="a" href="a.xhtml"/><item id="b" href="my%20c.png" properties="cover-image"/>'), { 'my c.png': PNG }),
  'one that is not there': await book(opf('<item id="a" href="a.xhtml"/><item id="b" href="gone.png" properties="cover-image"/>')),
  'one on another site': await book(opf('<item id="a" href="a.xhtml"/><item id="b" href="https://e.com/c.png" properties="cover-image"/>')),
  'two of the same id': await book(opf('<item id="b" href="c.png" properties="cover-image"/><item id="a" href="a.xhtml"/><item id="b" href="a.xhtml"/>')),
  'a prefix of its own': await zip({ mimetype: 'x', 'META-INF/container.xml': container('./x/../book.opf'), 'book.opf': '\ufeff<o:package xmlns:o="urn:x"><o:manifest><o:item id="b" href="c.png" properties="cover-image"/></o:manifest></o:package>', 'c.png': PNG }),
  'no chapters': await book('<package><manifest><item id="b" href="c.png"/></manifest></package>'),
  'a package that is broken': await book('<package><manifest></package>'),
  'a package that is gone': await zip({ mimetype: 'x', 'META-INF/container.xml': container('gone.opf') }),
  'no package': await zip({ mimetype: 'x', 'META-INF/container.xml': '<container/>' }),
  'no container': await zip({ mimetype: 'x', 'a.txt': 'y' }),
  'no book': new Blob(['this is no book']),
};
const made = [];
for (const [name, file] of Object.entries(books)) {
  let opened;
  try { opened = await app.openEpubPackage(file); } catch { /* it isn't one */ }
  made.push({ name, file: base64(await bytesOf(file)), opens: Boolean(opened), cover: opened ? await app.findCoverPath(opened) : null });
}

// ---- zips: in Rust with at most 10 files of 1000 bytes too
const whole = await bytesOf(await zip({ 'a.txt': 'small', 'b/ü%20c.txt': 'y'.repeat(900), 'big.txt': 'z'.repeat(1001), empty: '' }));
const changed = (change) => {
  const bytes = whole.slice();
  const at = [];
  const view = new DataView(bytes.buffer);
  for (let i = 0; i + 4 <= bytes.length; i += 1) if (view.getUint32(i, true) === 0x02014b50) at.push(i);
  return change(view, at) ?? bytes;
};
const zips = {
  whole,
  'with a remark': Buffer.concat([whole, Buffer.from('a remark')]),
  'one that says it is smaller': changed((view, at) => { view.setUint32(at[1] + 24, 10, true); }),
  'a stored one that says it is smaller': changed((view, at) => { view.setUint32(at[0] + 24, 2, true); }),
  'an encrypted one': changed((view, at) => { view.setUint16(at[0] + 8, 1, true); }),
  'one packed otherwise': changed((view, at) => { view.setUint16(at[1] + 10, 12, true); }),
  'one that is elsewhere': changed((view, at) => { view.setUint32(at[1] + 42, 3, true); }),
  'a broken list': changed((view, at) => { view.setUint32(at[1], 0, true); }),
  'cut short': whole.slice(0, -30),
  'without its beginning': whole.slice(20),
  nothing: new Uint8Array(),
  'too many': await bytesOf(await zip(Object.fromEntries(Array.from({ length: 11 }, (_, n) => [`${n}`, 'x'])))),
};
const read = [];
for (const [name, bytes] of Object.entries(zips)) {
  let there = null;
  try {
    const { entries } = await app.openZip(new Blob([bytes]), { maxEntries: 10, maxEntryBytes: 1000 });
    there = await Promise.all([...entries.values()].map(async (it) => [it.path, await it.blob().then(bytesOf).then(base64, () => null)]));
  } catch { /* it isn't one */ }
  read.push({ name, file: base64(bytes), files: there });
}

const paths = ['./a\\b/../c%20d.png', '../../x', 'a//b/', '100%.png', '%zz/a', '%ff', '%C3%BC', 'a%2Fb', '/a', '', 'a/%2e%2e/b', '%e2%82'].map((path) => [path, app.normalisePath(path)]);
const links = [
  ['x/y.html', 'a.png'], ['x/y.html', '../a.png'], ['x/y.html', '/a.png'], ['y.html', ' a.png '], ['x/y.html', '#it'], ['x/y.html', ''], ['x/y.html', 'a.png?b#c'], ['x/y.html', '//e.com/a'],
  ['x/y.html', 'HTTP://e.com/a'], ['x/y.html', 'data:image/png,x'], ['x/y.html', 'a:b'], ['x/y.html', './a%20b'], ['x/y.html', 'a#b?c'],
].map(([from, link]) => [from, link, app.resolveHref(from, link)?.path ?? null]);
writeFileSync(new URL('data/books.json', import.meta.url), `${JSON.stringify({ books: made, zips: read, paths, links })}\n`);
