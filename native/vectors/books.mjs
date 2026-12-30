// Which file of a book today's app takes for its cover, and how it reads zips and links in books, for client/src/book: node native/vectors/books.mjs
import { createRequire } from 'node:module';
import { writeFileSync } from 'node:fs';
import { load } from './app.mjs';

const { JSDOM } = createRequire(new URL('../../client/package.json', import.meta.url))('jsdom');
globalThis.window = new JSDOM('').window;
globalThis.DOMParser = window.DOMParser;
globalThis.XMLSerializer = window.XMLSerializer;
const app = await load(['utils/zip', 'services/epub/epubPackage', 'services/epub/epubBook', 'services/epub/sanitize', 'test/epubFixture', 'test/zipFixture']);
const { epub, xhtml, zip, PNG } = app;
const base64 = (bytes) => Buffer.from(bytes).toString('base64');
const bytesOf = async (blob) => new Uint8Array(await blob.arrayBuffer());

// ---- books
const files = { 'one.xhtml': xhtml('<p>1</p>'), 'images/c.png': PNG };
const page = (body, more = {}) => ({ files: { 'cover.xhtml': body, 'images/c.png': PNG, ...more }, spine: ['a'] });
const container = (path) => `<?xml version="1.0"?><container><rootfiles><rootfile full-path="${path}"/></rootfiles></container>`;
const opf = (inside, more = '') => `<package>${more}<metadata/><manifest>${inside}</manifest><spine><itemref idref="a"/></spine></package>`;
const book = (package_, more = {}) => zip({ mimetype: 'x', 'META-INF/container.xml': container('book.opf'), 'book.opf': package_, 'c.png': PNG, 'a.xhtml': xhtml(''), ...more });
const two = { 'one.xhtml': xhtml('<p>1</p>'), 'two.xhtml': xhtml('<p>2</p>') };
const contents = (body, more = {}) => ({ files: { ...two, 'nav.xhtml': xhtml(body), ...more }, properties: { 'nav.xhtml': 'nav' }, spine: ['a', 'b'] });
const point = (label, src, inside = '') => `<navPoint><navLabel><text>${label}</text></navLabel><content src="${src}"/>${inside}</navPoint>`;
const ncx = `<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/"><navMap>${point('One', 'one.xhtml', point('In\n it', 'one.xhtml#x'))}${point('', 'gone.xhtml')}<navPoint/>${point('Two', 'two.xhtml')}</navMap></ncx>`;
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
  'contents': await epub(contents('<nav><ol><li><a href="one.xhtml">no</a></li></ol></nav><nav epub:type="landmarks toc"><h1>x</h1><ol><li><a href="one.xhtml">One <i>and\n a half</i></a><ol><li><a href="two.xhtml#a%20b">1.1</a></li></ol></li><li><span>Part</span><ol><li><a href="../x/two.xhtml?q#%zz"> </a></li></ol></li><li>nothing</li><li><a href="https://e.com/">out</a></li><li><div><a href="one.xhtml">deep</a></div></li></ol></nav>')),
  'contents without a mark': await epub(contents('<nav><ol><li><a href="two.xhtml">Two</a></li></ol></nav>')),
  'contents without a list, and older ones': await epub(contents('<nav epub:type="toc"><p/></nav>', { 'toc.ncx': ncx })),
  'contents that are no XML': await epub(contents('<nav epub:type="toc"><ol><li><a href=one.xhtml>One<br></a></ol></nav>')),
  'older contents': await epub({ files: { ...two, 'toc.ncx': ncx }, spine: ['a', 'b'] }),
  'older contents by id': await epub({ files: { ...two, 'other.ncx': '<ncx/>', 'toc.ncx': ncx }, spine: ['a', 'b'], toc: 'd' }),
  'older contents that are broken': await epub({ files: { ...two, 'toc.ncx': ncx.replace('</navMap>', '') }, spine: ['a', 'b'] }),
  'a chapter twice': await epub({ files: { ...two, 'toc.ncx': ncx }, spine: ['b', 'a', 'b'] }),
  'two titles': await epub({ files, metadata: '<dc:title>Another</dc:title><dc:creator>B</dc:creator>', spine: ['a'] }),
  'no title': await book(opf('<item id="a" href="a.xhtml"/>').replace('<metadata/>', '<metadata><title> </title><creator> <b>A\n B</b> </creator></metadata>')),
};
const made = [];
for (const [name, file] of Object.entries(books)) {
  let opened;
  try { opened = await app.openEpubPackage(file); } catch { /* it isn't one */ }
  let read = null;
  try { read = await app.openBook(file); } catch { /* it has no chapters */ }
  const entries = (all) => all.map((it) => [it.label, it.index, it.fragment, entries(it.children)]);
  if (read) read = { title: read.title, author: read.author, chapters: read.chapterCount, contents: entries(read.contents) };
  made.push({ name, file: base64(await bytesOf(file)), opens: Boolean(opened), cover: opened ? await app.findCoverPath(opened) : null, read });
}

// ---- chapters: what's left of each once it's fit to show
const drawing = '<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><title>no</title><rect width="9" height="9"/></svg>';
const pages = [
  '<h1>A &amp; b</h1><p>One <b>two</b>\n three</p><ul><li>four</li></ul><pre>five\n six</pre>',
  '<p><a href="1.xhtml#x%20y">in</a> <a href="#z">here</a> <a href="gone.xhtml">gone</a> <a href="https://e.com/?a=b">out</a> <a href="MAILTO:a@e.com">mail</a> <a href="javascript:alert(1)">no</a> <a href="//e.com/">no</a> <a href="file:///etc/passwd">no</a> <a href="data:text/html,x">no</a></p>',
  '<p><img src="p.png" alt="p"/><img src="d.svg"/><img src="lie.png"/><img src="gone.png"/><img src="https://e.com/p.png"/><img src="data:image/png;base64,AA=="/></p>',
  '<script>no</script><style>p { color: red }</style><noscript>no</noscript><iframe>no</iframe><object>no</object><video>no</video><audio>no</audio><template>no</template><form>yes <input value="no"/><button>yes</button><textarea>yes</textarea></form><math><mi>x</mi></math><marquee>yes</marquee><nosuch>yes</nosuch><p onclick="no()">yes</p>',
  '<p>not<br>XML <b>at <i>all</b> &nbsp;&copy;</i><p>two',
];
const chapterFiles = { 'p.png': PNG, 'd.svg': drawing, 'lie.png': 'this is no picture', ...Object.fromEntries(pages.map((body, n) => [`${n}.xhtml`, xhtml(body)])) };
const chaptersBook = await epub({ files: chapterFiles, ids: Object.fromEntries(pages.map((_, n) => [`${n}.xhtml`, `c${n}`])), spine: pages.map((_, n) => `c${n}`) });
URL.createObjectURL = () => 'blob:pixels';
const shown = await app.openBook(chaptersBook);
const chapters = [];
for (let at = 0; at < pages.length; at += 1) {
  const { fragment } = await shown.chapter(at);
  const links = [...fragment.querySelectorAll('a[href]')].map((a) => {
    const inside = app.INTERNAL_LINK.exec(a.getAttribute('href'));
    return inside ? `${inside[1]}:${decodeURIComponent(inside[2])}` : a.getAttribute('href');
  });
  const pictures = [...fragment.querySelectorAll('img, .epub-svg-image')].map((it) => (it.localName !== 'img' ? 'drawing' : it.src.startsWith('blob:') ? 'pixels' : 'none'));
  fragment.querySelectorAll('style, svg').forEach((it) => it.remove());
  chapters.push({ at, text: fragment.textContent.replace(/\s+/g, ''), links, pictures });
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
  ['x/y.html', 'HTTP://e.com/a'], ['x/y.html', 'data:image/png,x'], ['x/y.html', 'a:b'], ['x/y.html', './a%20b'], ['x/y.html', 'a#b?c'], ['x/y.html', '#%C3%BC%zz'], ['x/y.html', '#%C3%BC'], ['x/y.html', '?a#b'],
].map(([from, link]) => [from, link, app.resolveHref(from, link)?.path ?? null, app.resolveHref(from, link)?.fragment ?? null]);
writeFileSync(new URL('data/books.json', import.meta.url), `${JSON.stringify({ books: made, zips: read, paths, links, chapters, chapters_book: base64(await bytesOf(chaptersBook)) })}\n`);
