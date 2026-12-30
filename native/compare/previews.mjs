// Previews of the links in what's sent from the native app, as somebody in today's gets them:
// node native/compare/previews.mjs <folder for the pictures>    (after: cargo build -p voicaw-app --features drive --example chat)
// The site is answered for by a proxy: the app never asks this computer for a page.
import http from 'node:http';
import { join } from 'node:path';
import { until } from './drive.mjs';
import { check, pair, wait } from './pair.mjs';

const out = process.argv[2] ?? '.';
const PROXY = 3415;
const asked = [];
const pages = {
  '/page': '<title>Tea &amp; toast</title><meta name="description" content="How to make both at once"><meta property="og:site_name" content="A kitchen"><meta name="theme-color" content="#e67e22">',
  '/other': '<title>Jam</title>', '/slow': '<title>Late</title>',
};
const proxy = http.createServer((request, response) => {
  const { host, pathname } = new URL(request.url);
  asked.push(pathname);
  const page = host === 'kitchen.test' && pages[pathname];
  setTimeout(() => response.writeHead(page ? 200 : 404, { 'content-type': 'text/html' }).end(page || 'nothing'), pathname === '/slow' ? 2500 : 0);
}).listen(PROXY, '127.0.0.1');
const through = { http_proxy: `http://127.0.0.1:${PROXY}`, no_proxy: '127.0.0.1,localhost' };
const { ann, does, open, close } = await pair(3412, ':120');
const titles = async () => (await does('previews', ann)).map((all) => all?.map((one) => one.title).join() ?? '');
const previews = (what, ...wanted) => until(what, async () => JSON.stringify(await titles()) === JSON.stringify(wanted))
  .catch(async () => { throw new Error(`Not so: ${what}. ${JSON.stringify(await titles())}`); }).then(() => console.log(`  ok   ${what}`));
const arrived = (count) => until('it to have arrived', async () => (await does('read', ann)).length === count);
let app;
try {
  app = await open('one', 'dark', '', through);
  const say = async (text) => { await app.click('message-box'); await app.type(text); await app.key('Return'); };
  await say('look: http://kitchen.test/page and http://kitchen.test/gone');
  await previews('today\'s app opens a preview of a page, and none of one that is not there', 'Tea & toast');
  const [[card]] = await does('previews', ann);
  check(card.description === 'How to make both at once' && card.provider.name === 'A kitchen' && card.color === 0xe67e22 && card.url === 'http://kitchen.test/page', 'it is all in it');
  await wait(300);
  await app.picture(join(out, 'previews-sent.png'));

  await say('slow http://kitchen.test/slow');
  await say('not waited for http://kitchen.test/page');
  await previews('the next message does not wait for a slow page', 'Tea & toast', '', 'Tea & toast');
  await previews('whose preview still comes', 'Tea & toast', 'Late', 'Tea & toast');
  check(asked.filter((path) => path === '/page').length === 1, 'a page is asked for once');

  // The last one's.
  await wait(300);
  await app.move([300, 60]);
  // Over its preview.
  await app.move([300, (await app.place('message-box'))[1] - 70]);
  await app.click('edit');
  await app.place('edit-box');
  await app.key('ctrl+a');
  await app.type('now http://kitchen.test/other');
  await app.key('Return');
  await app.gone('edit-box');
  await previews('an edited message gets those of its new text', 'Tea & toast', 'Late', 'Jam');
  await wait(300);
  await app.picture(join(out, 'previews-edited.png'));
  await app.close();

  app = undefined;
  asked.length = 0;
  app = await open('two', 'light', '', { ...through, NO_PREVIEWS: '1' });
  await app.shows('it is opened without them', ([, , all]) => all.length === 3);
  await app.click('message-box');
  await app.type('quiet http://kitchen.test/other');
  await app.key('Return');
  await arrived(4);
  await wait(1500);
  check(!asked.length && (await titles())[3] === '', 'no page is asked for when the setting is off');
} finally {
  await app?.close();
  await close();
  proxy.close();
}
console.log('all good');
