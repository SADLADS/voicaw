// What kind of link each is, and which addresses are public, for client/src/chat/links.rs and client/src/outside.rs: node native/vectors/links.mjs
import { createRequire } from 'node:module';
import { readFileSync, writeFileSync } from 'node:fs';
import { load } from './app.mjs';

globalThis.location = new URL('https://app.voicaw.com/');
globalThis.window = { location: globalThis.location };
const app = await load(['utils/linkPreviews', 'utils/youtube', 'utils/inviteLinks']);
const id = 'dQw4w9WgXcQ';
const links = [
  ...['youtu.be/', 'www.youtu.be/', 'youtube.com/watch?v=', 'www.youtube.com/watch?t=3&v=', 'm.youtube.com/shorts/', 'music.youtube.com/watch?v=', 'youtube-nocookie.com/embed/', 'youtube-nocookie.com/watch?v=', 'youtube.com/live/', 'youtube.com/v/', 'youtube.com/watch/?v=', 'notyoutube.com/watch?v='].map((start) => `https://${start}${id}`),
  'https://youtu.be/short', 'https://youtu.be/abc/def', `https://youtu.be/${id}?t=9`, `https://youtube.com/embed/${id}/x`, 'https://youtube.com/watch', 'https://youtube.com/shorts', `https://www.m.youtube.com/watch?v=${id}`, 'https://youtu.be/ünicode12',
  'https://x.test/a/cat.JPG?size=big', 'https://x.test/a.jpeg', 'https://x.test/a.avif#x', 'https://x.test/a.svg', 'https://x.test/clip.webm', 'https://x.test/clip.m4v', 'https://x.test/page.html', 'https://x.test/?file=cat.png', 'https://x.test/a.png/', 'https://x.test/a/my%20cat.png', 'https://x.test/a%zz.png', 'https://x.test/%ff.png', 'https://x.test/', 'https://www.x.test/a//', 'https://www.www.x.test', 'https://münchen.test/ü.png', 'https://x.test:8080/.png',
  ...['https://app.voicaw.com', 'https://voicaw.com', 'http://voicaw.com', 'https://a.b.voicaw.com', 'https://notvoicaw.com', 'https://voicaw.com:444', 'https://voicaw.com.test'].flatMap((host) => [`${host}/invite/Ab3dEf7h`, `${host}/guild/12?event=34`]),
  ...['/invite/a_b', '/invite/', '/invite/abc/', `/invite/${'a'.repeat(33)}`, '/invite/abc/d', '/guild/12/5?event=34&on=2026-10-27', '/guild/12?event=34&on=soon', '/guild/12?event=x', '/guild/12', '/guild/x?event=1', '/guild/12/?x=1&event=7'].map((path) => `https://voicaw.com${path}`),
].map((link) => new URL(link).href).map((link) => {
  const event = app.eventFromUrl(link);
  return {
    link, youtube: app.youtubeVideoId(link), kind: app.mediaLinkKind(link), name: app.linkFileName(link), site: app.siteOf(link),
    invite: app.inviteCodeFromUrl(link), event: event && [event.guildId, event.eventId, event.on ?? null],
  };
});
// It keeps this to itself: the same file, with it told.
const path = new URL('../../electron/safeFetch.js', import.meta.url);
const made = { exports: {} };
new Function('require', 'module', 'process', `${readFileSync(path, 'utf8')}\nmodule.exports = isPublicAddress;`)(createRequire(path), made, { env: {} });
const edges = [
  '0.0.0.0', '0.255.255.255', '1.0.0.0', '9.255.255.255', '10.0.0.0', '10.255.255.255', '11.0.0.0', '100.63.255.255', '100.64.0.0', '100.127.255.255', '100.128.0.0', '126.255.255.255', '127.0.0.1', '128.0.0.0', '169.253.255.255', '169.254.169.254', '169.255.0.0',
  '172.15.255.255', '172.16.0.0', '172.31.255.255', '172.32.0.0', '192.0.0.255', '192.0.1.0', '192.0.2.1', '192.0.3.0', '192.167.255.255', '192.168.1.1', '192.169.0.0', '198.17.255.255', '198.18.0.0', '198.19.255.255', '198.20.0.0', '198.51.100.7', '198.51.101.0', '203.0.113.1', '203.0.114.0', '223.255.255.255', '224.0.0.1', '239.1.1.1', '240.0.0.1', '255.255.255.255',
  '::', '::1', '::2', '::1.2.3.4', '::ffff:1.1.1.1', '::ffff:10.0.0.1', '::ffff:7f00:1', '64:ff9b::1.1.1.1', '64:ff9b::7f00:1', '64:ff9b:1::1', '64:ff9b:2::1', '100::1', '100:0:0:1::1', '2000::1', '2001::1', '2001:1::1', '2001:db8::1', '2001:db9::1', '2002::1', '2003::1', '2606:4700:4700::1111', 'fbff::1', 'fc00::1', 'fdff::1', 'fe00::1', 'fe80::1', 'febf::1', 'fec0::1', 'feff::1', 'ff02::1',
];
writeFileSync(new URL('data/links.json', import.meta.url), `${JSON.stringify({ links, addresses: edges.map((one) => [one, made.exports(one)]) })}\n`);
