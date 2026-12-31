// A channel's webhooks, beside today's app. Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive
//   node compare/webhooks.mjs <folder for pictures> [themes, or all] [--pictures | --acting]
import { mkdirSync, mkdtempSync, readFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, clipboard, sideBySide, until } from './drive.mjs';
import { desktop, used } from './computer.mjs';
import { WEB, asked, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-webhooks-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
const DIALOG = { x: 220, y: 0, width: 660, height: HEIGHT };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); };
const picture = join(out, 'picture.png');
execFileSync('convert', ['-size', '300x200', 'gradient:#e67e22-#2066a4', picture]);
const moving = join(out, 'moving.gif');
execFileSync('convert', ['-delay', '20', '-size', '300x200', 'xc:#e67e22', 'xc:#2066a4', 'xc:#2ecc71', '-loop', '0', moving]);
const notes = join(out, 'notes.txt');
execFileSync('cp', [new URL('webhooks.mjs', import.meta.url).pathname, notes]);
/** Of ann's, they may only change webhooks. */
let isLimited = false;
const change = (path, said) => {
  if (isLimited && said?.my_permissions != null && /\/guilds\/\d+$/.test(path)) said.my_permissions &= ~((1 << 4) | (1 << 5) | (1 << 10));
};
const today = await startToday();
const portal = await desktop();
const { signUp } = await import('../../e2e/helpers.mjs');

try {
  const ann = await signUp(today.browser, 'ann');
  const { page } = ann;
  const anns = (method, path, body) => asked(page, method, path, body);
  const { id: guild } = await anns('POST', 'guilds', { name: 'Club' });
  const { channels: [general], categories: [texts] } = await anns('GET', `guilds/${guild}`);
  const adds = async (name, more) => (await anns('POST', `guilds/${guild}/channels`, { name, categoryId: texts.id, ...more })).id;
  const [films] = [await adds('films'), await adds('chores', { type: 'list' })];
  const there = (channel = films) => anns('GET', `channels/${channel}/webhooks`);
  const avatar = `data:image/png;base64,${readFileSync(picture).toString('base64')}`;
  await anns('POST', `channels/${films}/webhooks`, { name: 'Film News', avatar });
  await anns('POST', `channels/${films}/webhooks`, { name: 'Reviews' });
  ok('a guild with a channel that has webhooks');

  /** What's opened for each picture, in today's app and in this one. */
  const opened = async (name) => {
    await page.locator('.guild-channel', { hasText: name }).click({ button: 'right' });
    await page.click('[role="menuitem"]:has-text("Edit Channel")');
    await page.click('.settings-tab:has-text("Webhooks")');
    await page.waitForSelector('.channel-webhooks .vc-form-row');
    await rest(300);
  };
  const theirs = {
    none: () => opened('general'),
    list: () => opened('films'),
    open: async () => { await theirs.list(); await page.click('.webhook-summary:has-text("Film News")'); },
    changed: async () => { await theirs.list(); await page.click('.webhook-summary:has-text("Reviews")'); await page.fill('.webhook-name-field input', 'Late Reviews'); },
    'delete': async () => { await theirs.open(); await page.click('.webhook-actions :text("Delete Webhook")'); },
  };
  const ours = (app) => {
    const opened = async (name) => {
      await app.place(`channel ${name}`);
      await app.move(`channel ${name}`);
      await rest(200);
      await app.click(`channel ${name}`, 3);
      await app.place('Edit Channel');
      await rest(300);
      await app.click('Edit Channel');
      await app.place('tab-webhooks');
      await rest(300);
      await app.click('tab-webhooks');
      await app.place('new-webhook');
      await rest(400);
    };
    const it = {
      opened,
      none: () => opened('general'),
      list: () => opened('films'),
      open: async () => { await it.list(); await app.click('webhook Film News'); await app.place('copy-webhook'); await rest(300); },
      changed: async () => { await it.list(); await app.click('webhook Reviews'); await app.place('webhook-name'); await rest(300); await app.click('webhook-name'); await app.key('ctrl+a'); await app.type('Late Reviews'); },
      'delete': async () => { await it.open(); await app.click('webhook-delete'); },
    };
    return it;
  };
  // Where nothing's under it.
  const AWAY = [1000, 690];

  const drawn = async (theme) => {
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    await page.goto(`${WEB}/guild/${guild}/${general.id}`);
    await page.locator('.guild-channel', { hasText: 'films' }).waitFor();
    await rest(600);
    for (const [what, open] of Object.entries(theirs)) {
      await open();
      await page.mouse.move(...AWAY);
      await rest(450);
      await page.screenshot({ path: join(out, `${what}-${theme}-today.png`) });
      await page.keyboard.press('Escape');
      await rest(250);
    }
  };

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':87', theme: themes[0], bus: portal.address, change }, async (first, { between, mine, start }) => {
    let app = first;
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    const goes = async () => {
      await app.click('guild Club');
      await app.place('channel general');
      await rest(400);
      await app.click('channel general');
      await rest(400);
    };
    const seen = async (theme) => {
      await goes();
      const ways = ours(app);
      for (const what of Object.keys(theirs)) {
        await ways[what]();
        await app.move([AWAY[0], AWAY[1] + 32]);
        await rest(400);
        await app.picture(join(out, `${what}-${theme}-native.png`), { moves: true });
        await app.key('Escape');
        await rest(300);
      }
    };
    if (!process.argv.includes('--acting')) {
      await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
      for (const theme of themes) {
        if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
        await Promise.all([drawn(theme), seen(theme)]);
        for (const what of Object.keys(theirs)) {
          const [native, now] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
          execFileSync('mogrify', ['-crop', `${DIALOG.width}x${DIALOG.height}+${DIALOG.x}+${DIALOG.y + 32}`, '+repage', native]);
          execFileSync('mogrify', ['-crop', `${DIALOG.width}x${DIALOG.height}+${DIALOG.x}+${DIALOG.y}`, '+repage', now]);
          console.log(`  ${what} ${theme}: ${sideBySide(native, now, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
        }
      }
    }
    if (process.argv.includes('--pictures')) return;

    await goes();
    let ways = ours(app);
    const one = async (name, channel) => (await there(channel)).find((it) => it.name === name);
    await ways.none();
    await app.click('new-webhook');
    await app.place('webhook Captain Hook');
    await app.place('webhook-name');
    await rest(300);
    const hook = await one('Captain Hook', general.id);
    await app.click('copy-webhook');
    await until('its address is copied', () => { try { return clipboard(app.display).endsWith(`/api/webhooks/${hook.id}/${hook.token}`); } catch { return false; } });
    const sent = await fetch(clipboard(app.display), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ content: 'A new film' }) });
    check(sent.ok, 'something can be sent to it');
    ok('one is made, opened, and its address copied');

    await app.click('webhook-name');
    await app.key('ctrl+a');
    await app.type('Films');
    await app.key('Return');
    await app.place('webhook Films');
    await app.gone('webhook-save');
    check((await one('Films', general.id)).id === hook.id, 'it is called that');
    ok('renamed with Enter');

    portal.answer(notes);
    await app.click('webhook-picture');
    await app.place('trouble');
    const picks = async (file) => {
      portal.answer(file);
      await app.click('webhook-picture');
      await app.place('apply-crop');
      await rest(600);
      await app.click('apply-crop');
      await app.gone('crop-frame');
      await app.place('webhook-save');
      await rest(300);
    };
    await picks(picture);
    check(!app.has('trouble'), 'that is over');
    await app.click('webhook-no-picture');
    await app.gone('webhook-save');
    check((await one('Films', general.id)).avatar_url === null, 'nothing is saved yet');
    await picks(moving);
    await app.click('webhook-save');
    await app.gone('webhook-save');
    const { avatar_url: address } = await one('Films', general.id);
    const file = Buffer.from(await (await fetch(new URL(address, WEB))).arrayBuffer());
    check(file.includes('ANIM') || file.subarray(0, 4).toString() === 'GIF8', 'it still moves');
    await rest(300);
    await app.picture(join(out, 'pictured.png'), { moves: true });
    await app.click('webhook-no-picture');
    await app.place('webhook-save');
    await app.click('webhook-save');
    await app.gone('webhook-save');
    check((await one('Films', general.id)).avatar_url === null, 'it has none any more');
    ok('its picture is cut out, moves, and goes');

    await app.click('webhook-delete');
    await app.click('webhook-keep');
    await app.click('webhook-delete');
    await app.place('webhook-delete-now');
    await rest(300);
    await app.click('webhook-delete-now');
    await app.gone('webhook Films');
    check((await there(general.id)).length === 0, 'it is gone');
    ok('deleted, once they were sure');

    await app.key('Escape');
    await app.gone('dialog');
    isLimited = true;
    app = await start();
    ways = ours(app);
    await goes();
    check(app.has('settings of general') && !app.has(`add to ${texts.name}`), 'there is a gear, but nothing to make one with');
    await app.move('channel chores');
    await rest(300);
    check(!app.has('settings of chores'), 'a list has none');
    await app.click('settings of general');
    await app.place('new-webhook');
    check(!app.has('tab-webhooks') && !app.has('channel-name') && app.has('done'), 'only its webhooks');
    await app.click('done');
    await app.gone('dialog');
    await app.click('channel films', 3);
    await app.place('Edit Channel');
    check(!app.has('Duplicate Channel') && !app.has('Delete Channel'), 'the menu has nothing else');
    await app.key('Escape');
    ok('those who may only change webhooks');
    isLimited = false;

    await rest(300);
    await app.click('settings of general');
    await app.place('new-webhook');
    await between.close();
    await app.click('new-webhook');
    await app.place('trouble');
    await app.picture(join(out, 'offline.png'), { moves: true });
    ok('without the server it says so');
  });
} finally {
  await portal.close();
  await today.close();
}
