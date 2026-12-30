// Chats with bots, with the real program against today's server, beside today's app.
// Needs cargo build -p voicaw-app --features drive --bins
//   node compare/bots.mjs <folder for pictures> [themes, or all] [--pictures: only those | --does: none]
// Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others (e2e/README.md).
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { API, WEB, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-bots-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const given = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = process.argv.includes('--does') ? [] : given[0] === 'all' ? THEMES : given.length ? given : ['dark', 'light'];
const PART = { x: 340, y: 0, width: SIZE.width - 340, height: SIZE.height - 32 };
const AWAY = [350, 40];
/** On the last message. */
const LAST = [700, 632];
const ok = (what) => console.log(`  ok   ${what}`);
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const clipboard = (display) => execFileSync('python3', ['-c', "import tkinter; it = tkinter.Tk(); it.withdraw(); print(it.clipboard_get(type='UTF8_STRING'), end='')"], { stdio: ['ignore', 'pipe', 'ignore'], env: { ...process.env, DISPLAY: display } }).toString();
const today = await startToday();
const { makeFriends, openChat, send, signUp } = await import('../../e2e/helpers.mjs');

/** What the page's own login asks of the API. */
const asks = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const answer = await fetch(`/api${path}`, { method, headers: { 'Content-Type': 'application/json', 'X-Voicaw-Session': JSON.parse(localStorage.getItem('login')).sid }, body: body && JSON.stringify(body) });
  const said = await answer.text();
  if (!answer.ok) throw new Error(`${method} ${path}: ${answer.status} ${said}`);
  return said ? JSON.parse(said) : null;
}, [method, path, body]);

/** A picture of its own colours, as a file. */
function drawn(name, size, colours) {
  const path = join(out, name);
  execFileSync('convert', ['-size', size, `gradient:${colours}`, path]);
  return { name, type: 'image/png', bytes: readFileSync(path) };
}

/** A second of a tone. */
function tone() {
  const rate = 8000;
  const bytes = Buffer.alloc(44 + rate * 2);
  bytes.write('RIFF', 0); bytes.writeUInt32LE(36 + rate * 2, 4); bytes.write('WAVEfmt ', 8); bytes.writeUInt32LE(16, 16);
  bytes.writeUInt16LE(1, 20); bytes.writeUInt16LE(1, 22); bytes.writeUInt32LE(rate, 24); bytes.writeUInt32LE(rate * 2, 28);
  bytes.writeUInt16LE(2, 32); bytes.writeUInt16LE(16, 34); bytes.write('data', 36); bytes.writeUInt32LE(rate * 2, 40);
  for (let at = 0; at < rate; at += 1) bytes.writeInt16LE(Math.round(Math.sin(at / 3) * 6000), 44 + at * 2);
  return { name: 'chime.wav', type: 'audio/wav', bytes };
}

try {
  const [ann, ben] = await Promise.all(['ann', 'ben'].map((name) => signUp(today.browser, name)));
  await makeFriends(ann, ben);
  const { page } = ann;
  await openChat(page, ben.id);
  await send(page, 'Hello ben');
  await page.setViewportSize({ width: SIZE.width, height: PART.height });
  const guild = await asks(page, 'POST', '/guilds', { name: 'Games' });
  /** A bot, and its chat with Ann. */
  const makes = async (name) => {
    const { id, token } = await asks(page, 'POST', '/applications', { name });
    await asks(page, 'POST', '/oauth2/authorize', { client_id: String(id), guild_id: guild.id, permissions: '3072' });
    const does = async (method, path, body, files = []) => {
      const headers = { Authorization: `Bot ${token}` };
      let sent = body && JSON.stringify(body);
      if (files.length) {
        sent = new FormData();
        sent.append('payload_json', JSON.stringify(body));
        files.forEach((file, at) => sent.append(`files[${at}]`, new Blob([file.bytes], { type: file.type }), file.name));
      } else if (body) {
        headers['Content-Type'] = 'application/json';
      }
      const answer = await fetch(`${API}/api/v10${path}`, { method, headers, body: sent });
      const said = await answer.text();
      if (!answer.ok) throw new Error(`the bot's ${method} ${path}: ${answer.status} ${said}`);
      return said ? JSON.parse(said) : null;
    };
    const channel = (await does('POST', '/users/@me/channels', { recipient_id: String(ann.id) })).id;
    const messages = `/channels/${channel}/messages`;
    return {
      name,
      id: Number(channel) - 2 ** 41,
      says: (body, files) => does('POST', messages, typeof body === 'string' ? { content: body } : body, files),
      edits: (id, body) => does('PATCH', `${messages}/${id}`, body),
      deletes: (id) => does('DELETE', `${messages}/${id}`),
      heard: async () => (await does('GET', messages)).map((one) => one.content),
    };
  };
  const chess = await makes('Chess');
  const files = await makes('Courier');
  const quiet = await makes('Quiet');
  const board = drawn('board.png', '640x360', '#446688-#aaccee');
  const small = drawn('small.png', '160x160', '#aa4466-#ffcc88');
  await chess.says("It's your move in **game 12**. ||Take the rook.||");
  await chess.says({
    embeds: [
      {
        title: 'Game 12', url: 'https://chess.test/12', color: 0x58_65_f2, timestamp: '2026-01-02T03:04:05.000Z', provider: { name: 'Chess Club' },
        author: { name: 'Kasparov', url: 'https://chess.test/k', icon_url: 'attachment://small.png' },
        description: 'Day 2 of 3, see [the rules](https://chess.test/rules):\n- *one* move a day\n- no `undo`\n\n||A trap||',
        fields: [
          { name: 'White', value: '**Ann**', inline: true }, { name: 'Black', value: 'Kasparov', inline: true }, { name: 'Clock', value: '23 h', inline: true }, { name: 'Last', value: 'e4', inline: true },
          { name: 'Moves', value: '```js\nconst moves = 12;\n```' },
        ],
        thumbnail: { url: 'attachment://small.png' }, image: { url: 'attachment://board.png' }, footer: { text: 'Move before midnight', icon_url: 'attachment://small.png' },
      },
      { description: 'Only this, 🎉' },
    ],
  }, [board, small]);
  await files.says('Your parcel:', [
    small, tone(), { name: 'label.txt', type: 'text/plain', bytes: Buffer.alloc(3000, 'a') },
    { name: 'invoice.pdf', type: 'application/pdf', bytes: Buffer.from('%PDF-1.4\n%%EOF') },
  ]);

  /** Today's, in this theme. */
  const shown = async (theme) => {
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    const shot = async (what) => {
      await page.mouse.move(...AWAY);
      await rest(500);
      await page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: PART });
    };
    const opens = async (bot, sees) => {
      await page.goto(`${process.env.E2E_BASE ?? page.url().split('/').slice(0, 3).join('/')}/dm/b/${bot.id}`);
      await page.waitForSelector(sees);
      await page.waitForFunction(() => [...document.querySelectorAll('.message-scroller img')].every((one) => one.complete));
      await rest(300);
    };
    await opens(chess, '.embed-footer');
    await shot('panels');
    await page.evaluate(() => { document.querySelector('.message-scroller').scrollTop = 0; });
    await shot('top');
    await opens(files, '.message-file-book');
    await shot('files');
    await opens(quiet, '.bot-dm-notice');
    await shot('empty');
    await page.click('button[aria-label="Delete conversation"]');
    await page.waitForSelector('.vc-dialog');
    await shot('deleting');
    await page.keyboard.press('Escape');
  };

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':96', theme: themes[0] ?? 'dark' }, async (first, { mine, start }) => {
    let app = first;
    const opens = async (one) => {
      // Until every chat's there, they move.
      await app.place(`row ${ben.name}`);
      await rest(700);
      await app.click(`row ${one.name}`);
      await app.place('chat-header');
    };
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    await opens(chess);
    await app.place('bot-notice');
    const native = (what, theme) => join(out, `${what}-${theme}-native.png`);
    const seen = async (theme) => {
      const shot = async (what) => {
        await app.move([AWAY[0], AWAY[1] + 32]);
        await rest(900);
        await app.picture(native(what, theme));
      };
      await opens(chess);
      await app.click('message-box');
      await shot('panels');
      await app.wheel([700, 400], -30);
      await shot('top');
      await opens(files);
      await app.click('message-box');
      await shot('files');
      await opens(quiet);
      await app.click('message-box');
      await shot('empty');
      await app.click('delete-conversation');
      await app.place('dialog');
      await shot('deleting');
      await app.key('Escape');
      await app.gone('dialog');
    };
    for (const theme of themes) {
      mine.wear(theme);
      app = await start();
      await Promise.all([shown(theme), seen(theme)]);
      for (const what of ['panels', 'top', 'files', 'empty', 'deleting']) {
        execFileSync('mogrify', ['-crop', `${PART.width}x${PART.height}+${PART.x}+${PART.y + 32}`, '+repage', native(what, theme)]);
        console.log(`  ${what} ${theme}: ${sideBySide(native(what, theme), join(out, `${what}-${theme}-today.png`), join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
      }
    }
    if (process.argv.includes('--pictures')) return;

    await opens(quiet);
    if (app.has('add')) throw new Error('Not so: there are files to send to a bot');
    await app.click('message-box');
    await app.type('Anybody there');
    await app.key('Return');
    const heard = (text) => until(`the bot to hear "${text}"`, async () => (await quiet.heard()).includes(text));
    await heard('Anybody there');
    ok('what is written gets there, and there is no + beside the box');
    await app.move(AWAY);
    await app.move(LAST);
    await app.place('edit');
    if (app.has('reply') || app.has('react')) throw new Error('Not so: a bot can be answered or reacted to');
    await app.click('edit');
    await app.place('edit-box');
    await app.type(' today');
    await app.key('Return');
    await heard('Anybody there today');
    ok('and it can be edited');

    const { id } = await quiet.says({ embeds: [{ title: 'One' }] });
    await app.place('panel One');
    await quiet.edits(id, { embeds: [{ title: 'Two' }] });
    await app.place('panel Two');
    await app.gone('panel One');
    await quiet.deletes(id);
    await app.gone('panel Two');
    ok("what the bot writes, changes and deletes is there and gone at once");

    // A picture of a bot's isn't encrypted, so it has a link.
    await page.goto(`${WEB}/dm/b/${files.id}`);
    const box = await page.locator('.message-scroller img[alt="small.png"]').boundingBox();
    await opens(files);
    await app.click('message-box');
    await rest(900);
    await app.click([box.x + box.width / 2, 32 + box.y + box.height / 2], 3);
    await app.place('menu');
    if (!app.has('Open Link') || app.has('Open Image')) throw new Error('Not so: its picture has a link to open');
    await app.click('Copy Link');
    await until('the link', () => { try { return /^https?:\/\/\S+small\.png/.test(clipboard(app.display)); } catch { return false; } });
    ok("a bot's picture has a link to copy and open");
    await opens(quiet);

    await app.click(`row ${quiet.name}`, 3);
    await app.place('menu');
    await app.click('Block');
    await app.place('dialog');
    await app.click('confirm');
    await app.place('unblock');
    await app.gone('message-box');
    ok('one that is blocked is only read');
    await app.click('unblock');
    await app.place('message-box');
    ok('until it is not any more');

    await app.click('delete-conversation');
    await app.place('dialog');
    await app.click('confirm');
    await app.gone(`row ${quiet.name}`);
    await app.gone('bot-notice');
    ok('deleted, and somebody else is there');
    await opens(files);
    await app.place('bot-notice');
    await asks(page, 'DELETE', `/bot-dms/${files.id}`);
    await app.gone('bot-notice');
    ok('one that is deleted elsewhere is left');
    await opens(chess);
    await app.place('bot-notice');
    await rest(1500);
    mine.wear('dark');
    const starting = async () => { app = await start(); };
    await asks(page, 'DELETE', `/bot-dms/${chess.id}`);
    await starting();
    await app.place(`row ${ben.name}`);
    await app.gone('bot-notice');
    ok('and one that went while the app was closed is not where it starts');
  });
} finally {
  await today.close();
}
console.log(`Pictures in ${out}`);
