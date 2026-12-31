// Searching a guild, beside today's app. Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive
//   node compare/guild-search.mjs <folder for pictures> [themes, or all] [--pictures | --acting]
import { mkdirSync, mkdtempSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide } from './drive.mjs';
import { used } from './computer.mjs';
import { WEB, asked, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-guild-search-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
/** Of the window under its title bar, what's compared. */
const PART = { x: 330, y: 0, width: SIZE.width - 330, height: HEIGHT };
const AWAY = [450, 400];
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); };
const today = await startToday();
const { signUp } = await import('../../e2e/helpers.mjs');
/** What's typed for each picture, and whether Enter's pressed. */
const PICTURES = { header: [null], filters: [''], channels: ['in:'], has: ['has:'], found: ['treasure', true], none: ['zebra', true], wrong: ['in:nowhere has:nothing', true] };

try {
  const [ann, ben] = await Promise.all(['ann', 'ben'].map((name) => signUp(today.browser, name)));
  const { page } = ann;
  const anns = (method, path, body) => asked(page, method, path, body);
  const bens = (method, path, body) => asked(ben.page, method, path, body);
  const { id: guild, channels: [general] } = await anns('POST', 'guilds', { name: 'Club' }).then(({ id }) => anns('GET', `guilds/${id}`));
  const { code } = await anns('POST', `guilds/${guild}/invites`, {});
  await bens('POST', `invites/${code}`);
  const adds = async (name, more) => (await anns('POST', `guilds/${guild}/channels`, { name, categoryId: general.category_id, ...more })).id;
  const [film, hidden] = [await adds('film-club'), await adds('grown-ups')];
  const { id: cooks } = await anns('POST', `guilds/${guild}/roles`, { name: 'Cooks' });
  await anns('PATCH', `guilds/${guild}/roles/${cooks}`, { color: 0xe67e22 });
  await anns('PUT', `guilds/${guild}/members/${ben.id}/roles`, { roleIds: [cooks] });
  const says = async (who, channel, content) => (await who('POST', `channels/${channel}/messages`, { content })).id;
  const map = await says(bens, film, 'The **treasure** map is under the old oak');
  const menu = await says(bens, film, `The menu: ${WEB}/dm/notes`);
  // More than a page of them, so that the first ones aren't there yet when the channel's opened.
  let last;
  for (let at = 1; at <= 60; at += 1) last = await says(at % 2 ? anns : bens, film, `chatter ${at}`);
  const look = await says(anns, general.id, `Look for <@&${cooks}> treasure, <@${ben.id}>`);
  const secret = await says(anns, hidden, 'A treasure for grown-ups');
  await anns('PATCH', `guilds/${guild}/channels/${hidden}`, { nsfw: true });
  check((await anns('GET', `guilds/${guild}`)).channels.find((it) => it.id === hidden).nsfw, 'a channel is not for everybody');
  ok('a guild with three channels');

  const drawn = async (theme) => {
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    await page.goto(`${WEB}/guild/${guild}/${general.id}`);
    await page.waitForSelector('.message-scroller :text("Look for")');
    await rest(800);
    for (const [what, [text, enters]] of Object.entries(PICTURES)) {
      const box = page.locator('.guild-search-input');
      if (text != null) { await box.click(); await box.fill(text); }
      if (enters) {
        await page.keyboard.press('Enter');
        await page.waitForSelector('.search-panel .search-result, .search-panel .pins-panel-empty, .search-panel .error-text');
      }
      await page.mouse.move(...AWAY);
      await rest(400);
      await page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: PART });
      if (enters) await page.click('.search-panel button[aria-label="Close"]');
    }
  };

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':87', theme: themes[0] }, async (first, { between, mine, start }) => {
    let app = first;
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    const goes = async (channel) => {
      if (!app.has(`channel ${channel}`)) await app.click('guild Club');
      await app.place(`channel ${channel}`);
      await rest(400);
      await app.click(`channel ${channel}`);
      await app.place('search-box');
      await rest(500);
    };
    const writes = async (text) => {
      await app.click('search-box');
      await app.key('ctrl+a');
      await app.key('BackSpace');
      if (text) await app.type(text);
    };
    const seen = async (theme) => {
      await goes('general');
      for (const [what, [text, enters]] of Object.entries(PICTURES)) {
        if (text != null) await writes(text);
        if (enters) { await app.key('Return'); await app.place('results'); await rest(400); }
        await app.move([AWAY[0], AWAY[1] + 32]);
        await rest(400);
        await app.picture(join(out, `${what}-${theme}-native.png`));
        if (enters) { await app.click('close-results'); await app.gone('results'); }
      }
    };
    if (!process.argv.includes('--acting')) {
      await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
      for (const theme of themes) {
        if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
        await Promise.all([drawn(theme), seen(theme)]);
        for (const what of Object.keys(PICTURES)) {
          const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
          execFileSync('mogrify', ['-crop', `${PART.width}x${PART.height}+${PART.x}+${PART.y + 32}`, '+repage', native]);
          console.log(`  ${what} ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
        }
      }
    }
    if (process.argv.includes('--pictures')) return;

    await goes('general');
    const finds = async (text, ...those) => {
      await writes(text);
      await app.key('Return');
      // What was found before goes first.
      await rest(500);
      for (const id of those) await app.place(`message ${id}`);
      if (!those.length) await app.place('no-results');
    };
    // The other channel's, from before what's there when it's opened. What was found stays.
    await finds('treas', map, look);
    await app.place('hidden-results');
    check(!app.has(`message ${secret}`), 'what is not for everybody is only counted');
    await app.click(`jump ${map}`);
    await app.place(`said ${map}`);
    await rest(800);
    await app.picture(join(out, 'jumped.png'));
    check(app.has('results') && app.has(`message ${look}`), 'what was found stays');
    await app.click(`jump ${look}`);
    await app.place(`said ${look}`);
    await app.gone(`said ${map}`);
    ok('found in every channel, and jumped to and back');

    await finds('in:film-club treasure', map);
    check(!app.has(`message ${look}`), 'only in that channel');
    await finds('has:link', menu);
    await finds(`from:${ann.name} treasure`, look);
    check(!app.has(`message ${map}`), 'only by them');
    await finds(`mentions:${ben.name}`, look);
    await finds('zebra');
    ok('by channel, by who, about whom and with what');

    await finds('chatter', last);
    await app.click('oldest');
    await app.place(`message ${menu + 1}`);
    const down = async () => { for (let at = 0; at < 8; at += 1) await app.wheel('results', 12); };
    await down();
    await app.click('more-results');
    await rest(700);
    await down();
    await app.place(`message ${menu + 50}`);
    ok('the oldest first, and more of them');

    await writes('in:clu');
    await app.place('offer 0');
    await app.key('Tab');
    await rest(200);
    await app.type('map');
    await app.key('Return');
    await app.place(`message ${map}`);
    ok('a channel is picked with the keyboard');

    // It's on every channel's page, with what was typed.
    await app.key('Escape');
    await app.click('channel film-club');
    await app.gone('results');
    await app.place('search-box');
    await rest(500);
    await app.type('straight away');
    await app.picture(join(out, 'other.png'));
    await app.key('ctrl+a');
    await app.key('BackSpace');
    ok('the next channel is ready to be written in');

    // A thread that's beside the channel stays there.
    const { id: thread } = await anns('POST', `channels/${film}/threads`, { name: 'Maps', messageId: last });
    await app.click(`summary ${thread}`);
    await app.place('thread-start');
    await finds('treas', map);
    await app.click(`jump ${map}`);
    await app.place(`said ${map}`);
    check(app.has('thread-pane'), 'the thread is still open');
    ok('jumped to beside a thread');

    await app.click('close-results');
    await between.close();
    await writes('treasure');
    await app.key('Return');
    await rest(1500);
    await app.picture(join(out, 'offline.png'));
    check(app.has('results') && !app.has('no-results'), 'it says that it could not');
    ok('without the server it says so');
  });
} finally {
  await today.close();
}
