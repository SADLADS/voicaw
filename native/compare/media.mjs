// Files, pictures and voice messages in a chat, in the real program, with somebody in today's app at the other end: sending them, what can't be
// had, and other sites' pictures. How they look is attachments.mjs, tray.mjs, voice.mjs and recording.mjs.
// Needs cargo build -p voicaw-decoder --bins, cargo build -p voicaw-app --features drive --bins and env.sh
//   node compare/media.mjs <folder for pictures>
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { epub, xhtml } from '../../client/src/test/epubFixture.js';
import { makePdf } from '../../client/src/services/pdf/testPdfs.js';
import { BARS, until } from './drive.mjs';
import { desktop, used } from './computer.mjs';
import { quietRoom } from './room.mjs';
import { startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-media-'));
mkdirSync(out, { recursive: true });
const folder = mkdtempSync(join(tmpdir(), 'voicaw-media-files-'));
const at = (name) => join(folder, name);
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });

// Large enough to have a smaller one beside it. The grain makes the file large, too.
const photo = (name, colour) => execFileSync('convert', ['-seed', '3', '-size', '2400x1600', `xc:${colour}`, '-attenuate', '0.3', '+noise', 'Gaussian', '-quality', '92', at(name)]);
photo('red.jpg', '#d02020');
photo('blue.jpg', '#2020d0');
photo('green.jpg', '#20a020');
writeFileSync(at('book.epub'), Buffer.from(await (await epub({ files: { 'one.xhtml': xhtml('<h1>One</h1>') }, spine: ['a'] })).arrayBuffer()));
writeFileSync(at('guide.pdf'), makePdf());
writeFileSync(at('words.txt'), 'words '.repeat(50));

let portal;
let room;
let today;
try {
  [portal, room, today] = await Promise.all([desktop(), quietRoom(folder), startToday(BARS)]);
  const { makeFriends, openChat, send, signUp } = await import('../../e2e/helpers.mjs');
  const [ann, ben] = await Promise.all(['ann', 'ben'].map((name) => signUp(today.browser, name)));
  await makeFriends(ann, ben);
  const { page } = ben;
  await openChat(page, ann.id);
  const put = [];
  page.on('request', (request) => { if (request.method() === 'PUT') put.push({ url: request.url().split('?')[0], size: request.postDataBuffer()?.length ?? 0 }); });
  const sends = async (name, type) => {
    put.length = 0;
    const [chooser] = await Promise.all([page.waitForEvent('filechooser'), page.click('.attach-button').then(() => page.click('text=Upload a file'))]);
    await chooser.setFiles({ name, mimeType: type, buffer: readFileSync(at(name)) });
    await page.waitForSelector('.attachment-tray');
    // Its smaller one is made meanwhile.
    await rest(1000);
    await send(page, `Here is ${name}`);
    await page.waitForFunction((said) => [...document.querySelectorAll('[data-msg-id]')].some((one) => one.textContent.includes(said) && /^\d+$/.test(one.dataset.msgId)), `Here is ${name}`);
    return [...put].sort((one, other) => one.size - other.size).map((one) => one.url);
  };
  const spoil = (url) => fetch(url, { method: 'PUT', body: 'nothing' });
  // The store loses the smaller one of the first, and both of the second.
  const red = await sends('red.jpg', 'image/jpeg');
  check(red.length === 2, `a large picture has a smaller one (${red.length})`);
  await spoil(red[0]);
  for (const url of await sends('blue.jpg', 'image/jpeg')) await spoil(url);
  await send(page, 'https://nowhere.invalid/cat.png');
  await send(page, 'last');
  await page.waitForFunction(() => [...document.querySelectorAll('[data-msg-id]')].some((one) => one.textContent.includes('last') && /^\d+$/.test(one.dataset.msgId)));

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':99', bus: portal.address, env: room.env }, async (first, { mine, start }) => {
    let app = first;
    await app.place('name');
    mine.wear('dark', { privacy: { link_pictures: false } });
    app = await start();
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    await app.place(`row ${ben.name}`);
    await rest(700);
    await app.click(`row ${ben.name}`);

    await app.place('save blue.jpg');
    const seen = async (name, colour) => {
      const path = join(out, `${name}.png`);
      await app.picture(path);
      return Number(execFileSync('convert', [path, '-fuzz', '15%', '-fill', 'white', '-opaque', colour, '-fill', 'black', '+opaque', 'white', '-format', '%[fx:mean*w*h]', 'info:']));
    };
    await until('the red one', async () => await seen('lost', '#d02020') > 20000);
    check(!app.has('save red.jpg'), 'the red one is a picture');
    ok('a picture whose smaller one is lost is shown itself, and one that is lost is a file');

    await app.click('show');
    await app.gone('show');
    await rest(500);
    await app.picture(join(out, 'asked.png'));
    check(!app.has('show'), 'nothing is left of it');
    ok("another site's picture waits for a click, and one that isn't there leaves nothing");

    const asks = async (what) => { await app.click('add'); await app.click(what); };
    const theirs = (selector) => page.waitForSelector(selector);
    await app.click('message-box');
    const asked = portal.said.length;
    await asks('Upload a file');
    await until('the dialog', () => portal.said.length > asked);
    portal.answer(['book.epub', 'guide.pdf', 'green.jpg', 'words.txt'].map(at).join('\t'));
    await app.place('spoiler');
    await rest(1500);
    // The last one's.
    await app.click('remove');
    await rest(300);
    await app.click('spoiler');
    await app.picture(join(out, 'tray.png'));
    await app.click('message-box');
    await app.key('Return');
    await app.gone('tray');
    await Promise.all([app.place('read book.epub'), app.place('read guide.pdf')]);
    await Promise.all(['[aria-label="Read book.epub"]', '[aria-label="Open guide.pdf"]', '.attachment-spoiler-reveal'].map(theirs));
    check(!(await page.textContent('body')).includes('words.txt'), 'what was taken away is not sent');
    await rest(500);
    await app.picture(join(out, 'sent.png'));
    await page.screenshot({ path: join(out, 'sent-today.png') });
    ok('a book, a PDF and a spoiler are attached and sent, and one that was taken away is not');

    await app.click('read book.epub');
    await app.place('book-reader');
    await app.key('Escape');
    await app.gone('book-reader');
    for (const [key, name, reader] of [['Return', 'book', 'book-reader'], ['space', 'book', 'book-reader']]) {
      await app.key(key);
      await app.place(reader);
      await app.key('Escape');
      await app.gone(reader);
      check(app.has(`read ${name}.epub`), 'the chat is there again');
    }
    ok('it is opened by the keyboard too');

    await app.click('message-box');
    await asks('Voice message');
    await app.place('recorder');
    await until('the microphone', room.listens);
    await app.click('delete-recording');
    await app.gone('recorder');
    await until('the microphone to be off', () => !room.listens());
    await asks('Voice message');
    await until('the microphone', room.listens);
    room.speaks();
    await rest(2000);
    await app.click('stop-recording');
    await until('the microphone to be off', () => !room.listens());
    await app.click('send-recording');
    await app.gone('recorder');
    await app.place('save voice-message.webm');
    await theirs('.voice-message');
    check(await page.locator('.voice-message').count() === 1, 'the one that was deleted is not sent');
    ok('a voice message is recorded, and sent, or deleted');

    const saved = join(out, 'voice.webm');
    rmSync(saved, { force: true });
    const before = portal.said.length;
    await app.click('save voice-message.webm');
    await until('where to', () => portal.said.length > before);
    portal.answer(saved);
    await until('it to be saved', () => existsSync(saved) && readFileSync(saved).subarray(0, 4).toString('hex') === '1a45dfa3');
    ok('and saved');
  });
} finally {
  await Promise.all([today?.close(), portal?.close(), room?.close()]);
  rmSync(folder, { recursive: true, force: true });
}
console.log(`Pictures in ${out}`);
