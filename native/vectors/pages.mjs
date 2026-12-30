// What today's app makes of pages (utils/pageEmbed.js), for client/src/page/card.rs: node native/vectors/pages.mjs
import { writeFileSync } from 'node:fs';
import { load } from './app.mjs';

const { embedFromResponse } = await load(['utils/pageEmbed']);
const meta = (name, content, by = 'property') => `<meta ${by}="${name}" content="${content}">`;
const title = (text) => meta('og:title', text);
const pages = [
  `<!doctype html><html><head><title>Fallback</title>${title('A &amp; B &#x2014; news')}<meta name="description" content="  Plain\n   description ">${meta('og:site_name', 'Example')}${meta('og:image', '/pic.png')}${meta('og:image:width', '1200')}${meta('og:image:height', '630')}${meta('twitter:card', 'summary_large_image', 'name')}${meta('theme-color', '#f80', 'name')}</head><body>${title('not this')}</body></html>`,
  '<title>Just a title</title><meta property="og:image" content="https://x.test/i.jpg">',
  `${title('Clip')}${meta('og:video', 'https://x.test/v.mp4')}${meta('og:video:type', 'video/mp4')}${meta('og:image', 'javascript:alert(1)')}`,
  `${title('Clip')}${meta('og:video', 'v.mp4')}${meta('og:video:type', 'Video/MP4')}${meta('og:video:width', '640px')}${meta('og:video:height', '-3')}${meta('og:image', '//cdn.test/a b.png')}${meta('og:type', 'article')}`,
  `${title('Clip')}${meta('og:video', 'https://x.test/player')}${meta('og:video:type', 'text/html')}`,
  '<html><body>hi</body></html>', '', '<title></title>', '<title> \n </title>',
  '<metadata><titlebar>no</titlebar><title>Yes</title><meta name="description" content="d">',
  '<TITLE class=x>Loud</TITLE>', '<title>never ends', '<title', '<title>a<b>c</title>', '<title\u00a0x>odd</title>', '<title\u0085x>odd</title><title>second</title>', '<title>one</title><title>two</title>',
  '<bodyguard><title>after</title>', '<body><title>in it</title>', '<BODY class="a"><title>in it</title>', '<title>before</title><body\n><title>in it</title>',
  `<meta name="description" content="${'word '.repeat(200)}">`, title('x'.repeat(256)), title('x'.repeat(257)), title(`${'x'.repeat(254)}  yz`), title('é😀'.repeat(85)), title('é😀'.repeat(86)),
  `<title>${'t'.repeat(4094)}</title>`, `<title>${'t'.repeat(4095)}</title>`, `<title>${'t'.repeat(4096)}</title>`, `<title>${'😀'.repeat(2047)}</title>`, `<title>${'😀'.repeat(2048)}</title>`,
  ...[8160, 8161, 8162, 8163, 8164, 8165].map((long) => `<meta name="description" content="${'d'.repeat(long)}">`), `<meta name="description" x="${'é'.repeat(8000)}" content="d">`,
  '<meta name=description content=bare>', "<meta name='description' content='it&apos;s \"quoted\"'>", '<meta content = "first" name = "description">', '<meta/name="description" content="slash">', '<meta\nname="description"\ncontent="lines">', '<meta name="description" content="a > b">', '<meta name="description" content="a" content="b">', '<meta name="description" content=>', '<meta name="description">', '<meta\u00a0name="description"\ufeffcontent\u2003=\u00a0"spaces">', '<meta name="description" content=a\u0085b>',
  `${title('')}<title>not used</title>`, `${title('')}<title>x</title>${meta('description', 'only', 'name')}`, `${meta('OG:Title', 'Large letters')}`, `${title('first')}${title('second')}`, meta('og:title', 'by name', 'name'), meta('description', 'item', 'itemprop'), '<meta property="" name="description" content="an empty one">', meta('twitter:title', 'T', 'name') + meta('twitter:description', 'D', 'name') + meta('twitter:image:src', 'https://x.test/t.png', 'name'),
  title('&lt;b&gt; &AMP; &copy;&nbsp;&hellip; &unknown; &#0; &#1114112; &#99999999999999999999; &#x1F600; &#65 &;'), title('&amp;lt;'), title('&#xD83D; half'), title('a\u0085b\u2028c\ufeffd'),
  ...['#abc', '#ABCDEF', ' #123 ', 'red', '#12', '#1234', '#gggggg', '', 'rgb(1,2,3)'].map((colour) => title('t') + meta('theme-color', colour, 'name')),
  ...['', ' ', 'a.png', '../a.png', '?x=1&amp;y=2', 'data:image/png;base64,AA', 'https://', 'https://ü.test/ä.png', 'HTTP://X.TEST/a', ' /b.png '].map((link) => title('t') + meta('og:image', link)),
  ...['12', ' 12', '+12', '12.9', '0', '99999', '100000', 'x', '', '1e3', '99999999999999'].map((size) => title('t') + meta('og:image', 'a.png') + meta('og:image:width', size)),
  meta('og:image', 'a.png'), meta('og:site_name', 'Only a site'), title('t') + meta('application-name', 'App', 'name'), title('t') + meta('og:type', 'article:x'), title('t') + meta('og:type', 'Article'), title('t') + meta('og:image', 'a.png') + meta('og:image:secure_url', 'https://x.test/safe.png'), title('t') + meta('twitter:card', 'Summary_Large_Image') + meta('og:image', 'a.png'),
];
const link = 'https://x.test/link';
const cases = pages.map((html) => ({ url: 'https://www.x.test/a/page', contentType: 'text/html', html }));
for (const contentType of ['image/png', 'image/svg+xml', 'video/mp4', 'video/ogg', 'video/x-matroska', 'application/zip', '']) cases.push({ url: 'https://cdn.test/file', contentType });
cases.push({ url: 'https://x.test/', contentType: 'application/xhtml+xml', html: '<title>X</title>' });
const made = cases.map((page) => ({ ...page, link, embed: embedFromResponse({ status: 200, ...page }, link) }));
// Half of an emoji, where it's cut or as a page writes it, can't be kept in Rust: left out before the "…", else the sign for it.
const whole = (_, value) => (typeof value === 'string' ? value.replace(/[\ud800-\udbff]…$/, '…').toWellFormed() : value);
writeFileSync(new URL('data/pages.json', import.meta.url), `${JSON.stringify(made, whole)}\n`);
