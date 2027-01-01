// A chat that's open behind another window isn't read until the app's in front again, and the server's told for how long
// the computer wasn't used, beside today's app (e2e/awayread.mjs). Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive
//   node compare/away-read.mjs <folder for pictures> [themes, or all] [--pictures | --acting]
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdirSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { WEB, asked, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-away-read-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const PAGE = { x: 0, y: 0, width: SIZE.width, height: SIZE.height - 32 };
const display = process.env.DRIVE_DISPLAY ?? ':87';
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); };

/** Without the title bar, which today's page hasn't. */
const cut = (name) => { const path = join(out, name); execFileSync('convert', [path, '-crop', `${PAGE.width}x${PAGE.height}+0+32`, '+repage', path]); return path; };

/** Another program's window, under the app's. */
async function elsewhere() {
  const window = spawn('python3', ['-uc', "import tkinter; it = tkinter.Tk(className='elsewhere'); it.title('elsewhere'); it.geometry('300x100+0+820'); it.update(); print('there'); it.mainloop()"], { env: { ...process.env, DISPLAY: display }, stdio: ['ignore', 'pipe', 'ignore'] });
  await once(window.stdout, 'data');
  return { close: async () => { const ended = once(window, 'exit'); window.kill(); await ended; } };
}

// Playwright's pages always think they're focused.
const focus = (page, is) => page.evaluate((is) => { document.hasFocus = () => is; window.dispatchEvent(new Event(is ? 'focus' : 'blur')); }, is);

const today = await startToday();
const { signUp, makeFriends, openChat, send } = await import('../../e2e/helpers.mjs');
try {
  const [ann, ben] = await Promise.all(['ann', 'ben'].map((name) => signUp(today.browser, name)));
  const { page } = ann;
  await page.setViewportSize({ width: PAGE.width, height: PAGE.height });
  await makeFriends(ann, ben);
  await openChat(ben.page, ann.id);
  await send(ben.page, 'hello');
  const anns = (method, path, body) => asked(page, method, path, body);
  const bens = (method, path, body) => asked(ben.page, method, path, body);
  const { id: guild, channels } = await anns('POST', 'guilds', { name: 'Reads' }).then(({ id }) => anns('GET', `guilds/${id}`));
  const channel = channels.find((it) => it.type === 'text');
  const { code } = await anns('POST', `guilds/${guild}/invites`, {});
  await bens('POST', `invites/${code}`);
  const mentions = (content) => bens('POST', `channels/${channel.id}/messages`, { content: `<@${ann.id}> ${content}` });
  const [row, dot, badge] = [`row ${ben.name}`, `unread ${ben.name}`, `mentions in ${channel.name}`];
  const dotToday = `#dm-sidebar a[href="/dm/${ben.id}"] .userdot.active`;
  const badgeToday = '.guild-channel.active .mention-badge';
  const lit = (selector, is) => page.waitForSelector(selector, { state: is ? 'attached' : 'detached', timeout: 10000 });
  ok('two friends and a guild');

  await used(out, { display, theme: themes[0] }, async (app, { between, mine, start }) => {
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    await app.place(row);
    let other = await elsewhere();
    const reads = () => between.asked.filter((it) => /^POST .*(dm-mark-read|\/read$)/.test(it)).length;
    const told = (what, is) => until(`the server to be told ${what}`, () => is(between.told.presence ?? {}), 40000);

    if (!process.argv.includes('--acting')) {
      for (const theme of themes) {
        if (theme !== themes[0]) { await other.close(); mine.wear(theme); app = await start(); other = await elsewhere(); }
        await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
        const both = async (what, path, mark, markToday, opens, writes) => {
          await app.front();
          // What was unread goes from the rail, which moves the rest up.
          await Promise.all([app.gone(dot), app.gone(badge)]);
          await rest(500);
          await opens();
          await app.place('message-box');
          await page.goto(`${WEB}${path}`);
          await page.waitForSelector('[contenteditable="true"]');
          await focus(page, false);
          await rest(700);
          await app.front('elsewhere');
          await told('that nobody looks', (it) => !it.visible);
          await writes(`this is unread, in ${theme}`);
          await Promise.all([app.place(mark), lit(markToday, true)]);
          await app.move([600, 850]);
          await page.mouse.move(600, 300);
          await rest(700);
          await app.picture(join(out, `${what}-${theme}-native.png`), { moves: true });
          await page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: PAGE });
          const part = `${what}-${theme}`;
          const differs = sideBySide(cut(`${part}-native.png`), join(out, `${part}-today.png`), join(out, `${part}.png`));
          console.log(`  ${part}: ${differs}`);
        };
        await both('direct', `/dm/${ben.id}`, dot, dotToday, async () => { if (!app.has(row)) await app.click('bird'); await app.click(row); }, (words) => send(ben.page, words));
        await both('channel', `/guild/${guild}/${channel.id}`, badge, badgeToday, () => app.click('guild Reads'), mentions);
        await app.front();
        await Promise.all([app.gone(badge), lit(badgeToday, false)]);
      }
    }

    if (!process.argv.includes('--pictures')) {
      // Her other device, which looks at nothing: it opens the last chat by itself.
      await page.goto(`${WEB}/dm`);
      await page.waitForSelector(`#dm-sidebar a[href="/dm/${ben.id}"]`);
      await focus(page, false);
      await app.front();
      if (!app.has(row)) await app.click('bird');
      await app.click(row);
      await app.place('message-box');
      await told('which chat she looks at', (it) => it.visible && it.chatId === String(ben.id));
      let before = reads();
      await send(ben.page, 'seen at once');
      await until('it to be read', () => reads() > before);
      await lit(dotToday, false);
      check(!app.has(dot), 'no dot for what is read at once');
      ok('a chat in front is read as it comes');

      await app.front('elsewhere');
      await told('that nobody looks', (it) => !it.visible);
      before = reads();
      await send(ben.page, 'while in another window');
      await send(ben.page, 'and another');
      await Promise.all([app.place(dot), lit(dotToday, true)]);
      await rest(1500);
      check(app.has(dot) && reads() === before, 'it stays unread');
      await lit(dotToday, true);
      ok('behind another window it has its dot, on both devices, and stays unread');
      await app.front();
      await Promise.all([app.gone(dot), lit(dotToday, false), app.place('new')]);
      await rest(500);
      check(reads() === before + 1, 'read once, up to the latest');
      ok("in front again it's read on both, with the line over what's new");

      await app.click('guild Reads');
      await app.place('message-box');
      await told('which channel she looks at', (it) => it.visible && it.chatId !== String(ben.id));
      await app.front('elsewhere');
      await told('that nobody looks', (it) => !it.visible);
      await mentions('look at this');
      const rail = '.nav-item:has(a[aria-label="Reads"]) .rail-mention-badge';
      await Promise.all([app.place(badge), app.place('mentions of Reads'), lit(rail, true)]);
      await rest(1000);
      check(app.has(badge), 'the mention stays');
      await app.front();
      await Promise.all([app.gone(badge), app.gone('mentions of Reads'), lit(rail, false)]);
      ok('a mention in the open channel the same, in the list and in the rail');

      await app.front('elsewhere');
      await told('that nobody looks', (it) => !it.visible);
      await mentions('never looked at');
      await app.place(badge);
      const seen = () => between.asked.filter((it) => it.endsWith(`channels/${channel.id}/read`)).length;
      before = seen();
      await app.click('bird');
      await app.place(row);
      await app.front();
      await rest(1000);
      check(app.has('mentions of Reads') && seen() === before, 'what was left unread stays so');
      ok("a chat that's left meanwhile stays unread");

      await app.front('elsewhere');
      await told('for how long nothing was pressed', (it) => it.awayMs > 12000 && it.awayMs < 60000);
      const [shown, pressed] = [between.told.at + between.told.presence.idleIn, Date.now()];
      await app.click([100, 860]);
      await told('that she used another window', (it) => between.told.at - it.awayMs > pressed - 500);
      check(Math.abs(between.told.at + between.told.presence.idleIn - shown) < 500, "she's shown as idle by the app alone");
      ok('the server knows for how long the computer was not used, in whatever window');
    }
    await other.close();
  });
  console.log('all good');
} finally {
  await today.close();
}
