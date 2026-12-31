// What bots add to their messages, the forms they show and what they say to one person, beside today's app.
// Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive
//   node compare/buttons.mjs <folder for pictures> [themes, or all; compact: dark, but on one line] [--pictures | --acting]
import { execFileSync } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { API, WEB, asked, startToday } from './today.mjs';

const WebSocket = createRequire(new URL('../../server/', import.meta.url))('ws');
const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-buttons-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack', 'compact'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
const PARTS = ['chat', 'sides', 'people', 'form', 'wrong'];
const PAGE = { x: 300, y: 0, width: SIZE.width - 300, height: HEIGHT };
const AWAY = [980, 600];
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); };
const json = { 'Content-Type': 'application/json' };
// What the app opens in the browser is written down.
const programs = mkdtempSync(join(tmpdir(), 'voicaw-programs-'));
const links = join(programs, 'links');
writeFileSync(join(programs, 'xdg-open'), `#!/bin/sh\nprintf '%s\\n' "$1" >> '${links}'\n`);
chmodSync(join(programs, 'xdg-open'), 0o755);
process.env.PATH = `${programs}:${process.env.PATH}`;
const today = await startToday();
const { signUp } = await import('../../e2e/helpers.mjs');
let socket;

try {
  const [ann, ben] = await Promise.all(['ann', 'ben'].map((name) => signUp(today.browser, name)));
  const { page } = ann;
  const anns = (method, path, body) => asked(page, method, path, body);
  const { id: guild } = await anns('POST', 'guilds', { name: 'Club' });
  const { channels: [general] } = await anns('GET', `guilds/${guild}`);
  const { code } = await anns('POST', `guilds/${guild}/invites`, {});
  await asked(ben.page, 'POST', `invites/${code}`);
  const { id: moderators } = await anns('POST', `guilds/${guild}/roles`, { name: 'Moderators', color: 0x2ecc71 });
  await anns('POST', `guilds/${guild}/channels`, { name: 'lounge', type: 'voice', categoryId: general.category_id });
  const { id: application, token } = await anns('POST', 'applications', { name: 'Helper' });
  await anns('POST', 'oauth2/authorize', { client_id: application, guild_id: guild, permissions: '3072' });

  // The bot.
  const bot = async (method, path, body) => {
    const response = await fetch(`${API}/api/v10/${path}`, { method, headers: { ...json, Authorization: `Bot ${token}` }, body: body && JSON.stringify(body) });
    check(response.ok, `the bot may ${method} ${path}: ${response.status}`);
    return response.status === 204 ? null : response.json();
  };
  const commands = await bot('PUT', `applications/${application}/commands`, ['roll', 'secret', 'slow'].map((name) => ({ name, description: name })));
  const heard = [];
  const FORM = {
    custom_id: 'report', title: 'Report a problem', components: [
      { type: 1, components: [{ type: 4, custom_id: 'title', label: 'What happened', style: 1, min_length: 5, max_length: 40, placeholder: 'In a few words' }] },
      { type: 1, components: [{ type: 4, custom_id: 'more', label: 'More about it', style: 2, required: false, value: 'It began when' }] },
      { type: 18, label: 'How bad is it', description: 'Be honest', component: { type: 3, custom_id: 'bad', options: [{ label: 'A little', value: '1', description: 'It can wait' }, { label: 'Very', value: '2', emoji: { name: '🔥' } }] } },
    ],
  };
  const row = (...components) => ({ type: 1, components });
  const button = (style, label, custom_id, more) => ({ type: 2, style, label, custom_id, ...more });
  socket = new WebSocket(`${API.replace('http', 'ws')}/api/gateway?v=10&encoding=json`);
  await new Promise((ready) => {
    socket.on('message', async (raw) => {
      const { op, t, d } = JSON.parse(raw.toString());
      if (op === 10) socket.send(JSON.stringify({ op: 2, d: { token, intents: 1 } }));
      if (t === 'READY') ready();
      if (t !== 'INTERACTION_CREATE') return;
      heard.push(d);
      const answer = (type, data) => fetch(`${API}/api/v10/interactions/${d.id}/${d.token}/callback`, { method: 'POST', headers: json, body: JSON.stringify({ type, data }) });
      const { name, custom_id: id } = d.data;
      if (name === 'roll') await answer(4, { content: 'You rolled **4**' });
      else if (name === 'secret') await answer(4, { content: 'Only for you', flags: 64, components: [row(button(2, 'Psst', 'psst'))] });
      else if (name === 'slow') await answer(5);
      else if (id === 'join') await answer(7, { content: 'Ready? You joined', components: [row(button(3, 'Joined', 'joined'))] });
      else if (id === 'psst') await answer(7, { content: 'Said once more', components: [] });
      else if (id === 'report' && d.type === 3) await answer(9, FORM);
      else if (d.type === 5 && heard.filter((one) => one.type === 5).length === 1) return;
      else if (id !== 'silent') await answer(6);
    });
  });
  const asks = (name) => anns('POST', `channels/${general.id}/command-interactions`, { command_id: commands.find((one) => one.name === name).id, options: [] });
  const said = (id) => heard.filter((one) => one.data.custom_id === id);

  await bot('POST', `channels/${general.id}/messages`, { content: 'Ready?', components: [
    row(button(1, 'Join', 'join', { emoji: { name: '🎲' } }), button(2, 'Not now', 'silent'), button(4, 'Report', 'report'), button(3, 'Full', 'full', { disabled: true }), { type: 2, style: 5, label: 'Rules', url: 'https://rules.test/' }),
  ] });
  await bot('POST', `channels/${general.id}/messages`, { content: 'Choose', components: [
    row({ type: 3, custom_id: 'sides', placeholder: 'Your sides', min_values: 1, max_values: 2, options: [{ label: 'White', value: 'w', description: 'Goes first', default: true }, { label: 'Black', value: 'b', emoji: { name: '♟️' } }, { label: 'Neither of them', value: 'n' }] }),
    row({ type: 7, custom_id: 'who' }),
    row({ type: 8, custom_id: 'where', placeholder: 'A channel' }),
  ] });
  await asks('roll');
  await asks('slow');
  ok('a bot with something to press');

  const drawn = async (theme, turn) => {
    const shot = async (what) => { await page.mouse.move(...AWAY); await rest(600); await page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: PAGE }); };
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name === 'compact' ? 'dark' : name); localStorage.setItem('messageDisplay', name === 'compact' ? name : 'cozy'); }, theme);
    await page.goto(`${WEB}/guild/${guild}/${general.id}`);
    await page.waitForSelector('.bot-select-field');
    // What comes with later pieces. The dots are brighter by turns.
    await page.addStyleTag({ content: '.threads-button, .channel-header .guild-search, .channel-header [class*="search"] { display: none !important; }' });
    await turn();
    await page.waitForSelector('.ephemeral-footer');
    await shot('chat');
    const opens = async (at, what) => {
      await page.locator('.bot-select-field').nth(at).click();
      await page.waitForSelector('.bot-select-menu');
      await shot(what);
      await page.keyboard.press('Escape');
    };
    await opens(0, 'sides');
    await opens(1, 'people');
    await page.click('.bot-button:has-text("Report")');
    await page.waitForSelector('.bot-modal');
    await shot('form');
    await page.click('.bot-modal button[type="submit"]');
    await page.waitForSelector('.bot-modal .error-msg');
    await shot('wrong');
    await page.keyboard.press('Escape');
  };

  const DISPLAY = process.env.DRIVE_DISPLAY ?? ':92';
  await used(out, { display: DISPLAY, theme: themes[0] }, async (first, { mine, start }) => {
    let app = first;
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    const away = () => app.move([AWAY[0], AWAY[1] + 32]);
    const goes = async () => {
      if (!app.has('channel general')) await app.click('guild Club');
      await app.place('channel general');
      await rest(300);
      await app.click('channel general');
      await app.place('part Join');
      await app.place('thinking');
      await rest(500);
    };
    const seen = async (theme, turn) => {
      const shot = async (what) => { await away(); await rest(500); await app.picture(join(out, `${what}-${theme}-native.png`), { moves: true }); };
      await goes();
      await turn();
      await app.place('dismiss');
      await shot('chat');
      const opens = async (id, what) => {
        await app.click(`select ${id}`);
        await app.place('choices');
        await shot(what);
        await app.key('Escape');
        await app.gone('choices');
      };
      await opens('sides', 'sides');
      await opens('who', 'people');
      await app.click('part Report');
      await app.place('field What happened');
      await shot('form');
      await app.click('confirm');
      await app.place('trouble');
      await shot('wrong');
      await app.key('Escape');
      await app.gone('dialog');
    };
    if (!process.argv.includes('--acting')) {
      await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
      for (const theme of themes) {
        if (theme !== themes[0]) { mine.wear(...(theme === 'compact' ? ['dark', { messages: theme }] : [theme])); app = await start(); }
        // Both have to be there for what's only told once.
        let there = 0;
        let tell;
        const told = new Promise((done) => { tell = done; });
        const turn = async () => { there += 1; if (there === 2) { await asks('secret'); tell(); } await told; };
        await Promise.all([drawn(theme, turn), seen(theme, turn)]);
        for (const what of PARTS) {
          const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
          execFileSync('mogrify', ['-crop', `${PAGE.width}x${PAGE.height}+${PAGE.x}+${PAGE.y + 32}`, '+repage', native]);
          console.log(`  ${what} ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
        }
      }
    }
    if (process.argv.includes('--pictures')) return;

    if (!app.has('part Join')) await goes();
    // One the bot doesn't answer.
    await app.click('part Not now');
    await app.place('part-trouble');
    await away();
    await rest(300);
    await app.picture(join(out, 'silent.png'), { moves: true });
    await app.gone('part-trouble');
    ok('a bot that is silent, for a while');

    const before = heard.length;
    await app.click('part Rules');
    await until('the link to be opened', () => existsSync(links) && readFileSync(links, 'utf8') === 'https://rules.test/\n');
    await app.click('part Full');
    await rest(500);
    check(heard.length === before, 'neither a link nor what is off asks the bot');
    ok('a link opens in the browser');

    // Several, by hand and with the keyboard.
    await app.click('select sides');
    await app.click('choice Black');
    await app.click('choice Neither of them');
    await app.click('choices-done');
    await until('both to be sent', () => said('sides').length === 1);
    check(`${said('sides')[0].data.values}` === 'w,b', `no more than two are chosen: ${said('sides')[0].data.values}`);
    await rest(500);
    await app.click('select sides');
    await app.place('choices');
    for (const key of ['Down', 'space', 'Down', 'Down', 'space', 'Tab', 'Return']) await app.key(key);
    await until('the last to be sent', () => said('sides').length === 2);
    check(`${said('sides')[1].data.values}` === 'n', `what was ticked before is back, and gone: ${said('sides')[1].data.values}`);
    ok('several are ticked and sent');

    // One, at once.
    await rest(500);
    await app.click('select who');
    await app.click('choice Moderators');
    await until('a role to be sent', () => said('who').length === 1);
    check(`${said('who')[0].data.values}` === `${moderators}`, 'the role was chosen');
    await rest(500);
    await app.click('select where');
    await app.place('choice lounge');
    // Beside it: it closes.
    await app.click('message-box');
    await app.gone('choices');
    await app.click('select where');
    await app.click('choice lounge');
    await until('a channel to be sent', () => said('where').length === 1);
    ok('one is chosen at once');

    // A form.
    await rest(500);
    await app.click('part Report');
    await app.place('field What happened');
    await rest(300);
    await app.type('abc');
    await app.key('Return');
    await app.place('trouble');
    check(!heard.some((one) => one.type === 5), 'what is too short is not sent');
    await app.type(' and d');
    await app.click('option Very');
    await app.click('confirm');
    // The bot doesn't answer the first time.
    await until('the form to be sent', () => heard.some((one) => one.type === 5));
    await rest(4500);
    check(app.has('confirm') && app.has('trouble'), 'it stays, with why it was not taken');
    await app.picture(join(out, 'refused.png'), { moves: true });
    await app.key('Escape');
    await app.gone('confirm');
    // The server takes each only once.
    await app.click('part Report');
    await app.place('field What happened');
    await rest(300);
    await app.type('abc and d');
    await app.click('option Very');
    await app.click('confirm');
    await app.gone('confirm');
    await until('the form to be sent again', () => heard.filter((one) => one.type === 5).length === 2);
    const sent = JSON.stringify(heard.findLast((one) => one.type === 5).data.components);
    check(sent.includes('abc and d') && sent.includes('It began when') && sent.includes('["2"]'), `all of it's sent: ${sent}`);
    ok('a form is filled in');

    // To them alone.
    for (let left = 0; left < 9 && app.has('dismiss'); left += 1) { await app.click('dismiss'); await rest(400); }
    check(!app.has('dismiss'), 'what was said before is gone');
    await asks('secret');
    const [left, top] = await app.place('part Psst');
    await app.click([Math.round(left + 200), Math.round(top + 10)], 3);
    await rest(500);
    check(!app.has('menu'), 'nothing else can be done to it');
    await app.click('part Psst');
    await app.gone('part Psst');
    await rest(300);
    await app.click('dismiss');
    await app.gone('dismiss');
    ok('what is said to them alone changes, and goes');

    // The message changes.
    await app.click('part Join');
    await app.place('part Joined');
    await app.gone('part Report');
    await away();
    await rest(300);
    await app.picture(join(out, 'joined.png'), { moves: true });
    ok('a message is another one after it was pressed');
  });
} finally {
  socket?.close();
  await today.close();
  rmSync(programs, { recursive: true, force: true });
}
