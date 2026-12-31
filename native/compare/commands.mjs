// Bots' commands beside today's app: the list for "/", what one asks for, and those for a message and for somebody.
// Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive
//   node compare/commands.mjs <folder for pictures> [themes, or all] [--pictures | --acting]
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { desktop, used } from './computer.mjs';
import { API, WEB, asked, startToday } from './today.mjs';

const WebSocket = createRequire(new URL('../../server/', import.meta.url))('ws');
const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-commands-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
const PARTS = ['list', 'scrolled', 'found', 'asked', 'wrong', 'suggested', 'plain', 'apps', 'card'];
const PAGE = { x: 300, y: 0, width: SIZE.width - 300, height: HEIGHT };
const AWAY = [600, 90];
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); };
const json = { 'Content-Type': 'application/json' };
const file = join(out, 'a map.txt');
writeFileSync(file, 'It is here');
const today = await startToday();
const portal = await desktop();
const { signUp } = await import('../../e2e/helpers.mjs');
const sockets = [];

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

  const heard = [];
  /** Another member that's a program. */
  const bot = async (name, commands, answers) => {
    const { id, token } = await anns('POST', 'applications', { name });
    await anns('POST', 'oauth2/authorize', { client_id: id, guild_id: guild, permissions: '3072' });
    const registered = await fetch(`${API}/api/v10/applications/${id}/commands`, { method: 'PUT', headers: { ...json, Authorization: `Bot ${token}` }, body: JSON.stringify(commands) });
    check(registered.ok, `the commands are taken: ${registered.status} ${registered.ok || await registered.text()}`);
    const socket = new WebSocket(`${API.replace('http', 'ws')}/api/gateway?v=10&encoding=json`);
    sockets.push(socket);
    await new Promise((ready) => {
      socket.on('message', async (raw) => {
        const { op, t, d } = JSON.parse(raw.toString());
        if (op === 10) socket.send(JSON.stringify({ op: 2, d: { token, intents: 1 } }));
        if (t === 'READY') ready();
        if (t !== 'INTERACTION_CREATE') return;
        heard.push(d);
        const answer = answers(d);
        if (answer) await fetch(`${API}/api/v10/interactions/${d.id}/${d.token}/callback`, { method: 'POST', headers: json, body: JSON.stringify({ type: answer[0], data: answer[1] }) });
      });
    });
  };
  const option = (type, name, description, more) => ({ type, name, description, ...more });
  await bot('Helper', [
    { name: 'everything', description: 'Asks for one of each, whatever there is to be asked for', options: [
      option(3, 'city', 'Which city', { required: true, autocomplete: true }),
      option(4, 'days', 'How many days', { required: true, min_value: 1, max_value: 7 }),
      option(5, 'metric', 'In Celsius'), option(6, 'for', 'Who it is for'), option(7, 'where', 'Which channel'), option(8, 'role', 'Which role'),
      option(9, 'whoever', 'Somebody or several'), option(3, 'unit', 'Of what', { choices: [{ name: 'Kilometres', value: 'km' }, { name: 'Miles', value: 'mi' }] }),
      option(11, 'map', 'A file'), option(3, 'note', 'Anything else', { min_length: 3 }),
    ] },
    { name: 'admin', description: 'For moderators', options: [
      option(1, 'ban', 'Out with them', { options: [option(6, 'who', 'Whom', { required: true })] }),
      option(2, 'role', 'Of roles', { options: [option(1, 'add', 'One more', { options: [option(3, 'name', 'What it is called', { required: true })] })] }),
    ] },
    { name: 'roll', description: 'Throws a die' }, { name: 'silent', description: 'Says nothing at all' }, { name: 'form', description: 'Asks for more' },
    { type: 3, name: 'Quote' }, { type: 3, name: 'Silent' }, { type: 2, name: 'Greet' }, { type: 2, name: 'Look at it all' }, { type: 2, name: 'Silent' },
  ], ({ type, data }) => {
    if (type === 4) {
      const typed = String(data.options.find((one) => one.focused)?.value ?? '').toLowerCase();
      return [8, { choices: ['London', 'Lisbon', 'Leeds', 'Paris'].filter((one) => one.toLowerCase().startsWith(typed)).map((one) => ({ name: one, value: `${one.toLowerCase()}-1` })) }];
    }
    if (data.name?.toLowerCase() === 'silent') return null;
    if (data.name === 'form') return [9, { custom_id: 'more', title: 'A bit more', components: [{ type: 1, components: [{ type: 4, custom_id: 'what', label: 'What', style: 1 }] }] }];
    return [4, { content: `Done: ${data.name}` }];
  });
  await bot('Weather', ['forecast', 'rain', 'snow', 'storm', 'wind', 'banner'].map((name) => ({ name, description: `About ${name}` })), ({ data }) => [4, { content: `Done: ${data.name}` }]);
  await asked(ben.page, 'POST', `channels/${general.id}/messages`, { content: 'Quote me on this' });
  ok('two bots with commands');

  const box = '#dm-input';
  const row = `.member-row[data-user-id="${ben.id}"]`;
  const message = '.message-scroller :text("Quote me on this")';
  const drawn = async (theme) => {
    const shot = async (what) => { await page.mouse.move(...AWAY); await rest(500); await page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: PAGE }); };
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    await page.goto(`${WEB}/guild/${guild}/${general.id}`);
    await page.waitForSelector(message);
    await page.waitForSelector(row);
    // What comes with later pieces.
    await page.addStyleTag({ content: '.threads-button, .channel-header .guild-search, .channel-header [class*="search"] { display: none !important; }' });
    await page.click(box);
    await page.keyboard.type('/');
    await page.waitForSelector('.command-suggestions');
    await shot('list');
    for (let down = 0; down < 9; down += 1) await page.keyboard.press('ArrowDown');
    await shot('scrolled');
    await page.keyboard.type('ban');
    await shot('found');
    for (let back = 0; back < 3; back += 1) await page.keyboard.press('Backspace');
    await page.keyboard.type('every');
    await page.keyboard.press('Enter');
    await page.waitForSelector('.command-composer');
    await page.waitForSelector('.command-option-choice:has-text("Lisbon")');
    await page.keyboard.type('L');
    await rest(800);
    await shot('suggested');
    await page.keyboard.press('Backspace');
    await page.focus('#command-option-days');
    await shot('asked');
    await page.keyboard.type('9');
    await page.fill('#command-option-note', 'ab');
    await page.click('.command-composer button[type="submit"]');
    // The browser says some of it by itself: only the app's own words are wanted.
    await page.evaluate(() => { document.querySelector('.command-composer').noValidate = true; });
    await page.click('.command-composer button[type="submit"]');
    await page.waitForSelector('.command-composer-error');
    await shot('wrong');
    await page.click('.command-composer-close');
    await page.waitForSelector('.command-composer', { state: 'detached' });
    await page.click(box);
    await page.keyboard.type('/roll');
    await page.keyboard.press('Enter');
    await page.waitForSelector('.command-composer');
    await shot('plain');
    await page.keyboard.press('Escape');
    await page.locator(message).click({ button: 'right' });
    await page.getByRole('menuitem', { name: /Apps/ }).click();
    await page.getByRole('menuitem', { name: /Quote/ }).waitFor();
    await shot('apps');
    await page.keyboard.press('Escape');
    await page.keyboard.press('Escape');
    await page.click(row);
    await page.waitForSelector('.member-card-app');
    await shot('card');
    await page.keyboard.press('Escape');
  };

  const DISPLAY = process.env.DRIVE_DISPLAY ?? ':92';
  await used(out, { display: DISPLAY, theme: themes[0], bus: portal.address }, async (first, { mine, start }) => {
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
      await app.place(`author ${ben.name}`);
      await app.place(`member ${ben.name}`);
      await app.click('message-box');
      await rest(700);
    };
    const menu = async () => {
      const [left, top] = await app.place(`author ${ben.name}`);
      await app.click([Math.round(left + 20), Math.round(top + 32)], 3);
      await app.place('menu');
      await rest(200);
      await app.click('Apps');
      await app.place('submenu');
    };
    const command = async (name) => {
      await app.click('message-box');
      await app.type(`/${name}`);
      await app.place(`command ${name}`);
      await app.key('Return');
      await app.place('filling');
      await rest(200);
    };
    const seen = async (theme) => {
      const shot = async (what) => { await away(); await rest(500); await app.picture(join(out, `${what}-${theme}-native.png`)); };
      await goes();
      await app.type('/');
      await app.place('commands');
      await shot('list');
      for (let down = 0; down < 9; down += 1) await app.key('Down');
      await shot('scrolled');
      await app.type('ban');
      await shot('found');
      for (let back = 0; back < 3; back += 1) await app.key('BackSpace');
      await app.type('every');
      await app.key('Return');
      await app.place('suggestion Lisbon');
      await app.type('L');
      await rest(800);
      await shot('suggested');
      await app.key('BackSpace');
      await app.click('asked days');
      await shot('asked');
      await app.type('9');
      await app.click('asked note');
      await app.type('ab');
      await app.click('run-command');
      await app.place('command-trouble');
      await shot('wrong');
      await app.click('leave-command');
      await app.gone('filling');
      await command('roll');
      await shot('plain');
      await app.key('Escape');
      await app.gone('filling');
      await menu();
      await shot('apps');
      await app.key('Escape');
      if (app.has('menu')) await app.key('Escape');
      await app.gone('menu');
      await app.click(`member ${ben.name}`);
      await app.place('app Greet');
      await shot('card');
      await app.key('Escape');
      await app.gone('card');
    };
    if (!process.argv.includes('--acting')) {
      await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
      for (const theme of themes) {
        if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
        await Promise.all([drawn(theme), seen(theme)]);
        for (const what of PARTS) {
          const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
          execFileSync('mogrify', ['-crop', `${PAGE.width}x${PAGE.height}+${PAGE.x}+${PAGE.y + 32}`, '+repage', native]);
          console.log(`  ${what} ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
        }
      }
    }
    if (process.argv.includes('--pictures')) return;

    const ran = (name) => heard.filter((one) => one.type === 2 && one.data.name === name);
    if (!app.has(`author ${ben.name}`)) await goes();
    // The list.
    await app.click('message-box');
    await app.type('/');
    await app.place('command everything');
    await app.key('Escape');
    await app.gone('commands');
    await app.type('sto');
    await app.place('command storm');
    check(!app.has('command rain'), 'only what is typed is found');
    await app.type(' x');
    await app.gone('commands');
    for (let back = 0; back < 6; back += 1) await app.key('BackSpace');
    await app.type('/');
    await app.gone('commands');
    await app.type('w');
    await app.click('command wind');
    await app.place('filling');
    // With nothing to fill in, the keyboard's at its button.
    await rest(300);
    await app.key('Return');
    await until('it to be run', () => ran('wind').length === 1);
    await app.gone('filling');
    ok('found, picked and run');
    await rest(300);
    await app.type('typed');
    await rest(300);
    check(app.has('message-box') && !app.has('commands'), 'the box is back');
    for (let back = 0; back < 5; back += 1) await app.key('BackSpace');

    // All that can be asked for.
    await command('everything');
    await app.type('li');
    await app.click('suggestion Lisbon');
    await app.gone('bot-suggestions');
    await app.key('Tab');
    await app.type('3');
    const chooses = async (what, one) => {
      await app.click(`asked ${what}`);
      await app.place('menu');
      await rest(200);
      await app.click(one);
      await app.gone('menu');
    };
    await chooses('metric', 'True');
    await chooses('for', ben.name);
    await chooses('where', '#lounge');
    await chooses('role', '@Moderators');
    await app.click('asked whoever');
    await app.place('menu');
    await rest(300);
    await app.picture(join(out, 'whoever.png'));
    await app.click('@Moderators');
    await app.gone('menu');
    await chooses('unit', 'Miles');
    const before = portal.said.length;
    await app.click('asked map');
    await until('the dialog', () => portal.said.length > before);
    portal.answer(file);
    await rest(500);
    await away();
    await rest(300);
    await app.picture(join(out, 'filled.png'));
    await app.click('asked note');
    await app.type('fine');
    await app.key('Return');
    await until('all of it to be sent', () => ran('everything').length === 1);
    const { options, resolved } = ran('everything')[0].data;
    const sent = Object.fromEntries(options.map((one) => [one.name, one.value]));
    check(sent.city === 'lisbon-1' && sent.days === 3 && sent.metric === true && sent.unit === 'mi' && sent.note === 'fine', `what was typed is sent: ${JSON.stringify(sent)}`);
    check(Number(sent.for) === ben.id && Number(sent.role) === moderators && Number(sent.whoever) === moderators, `and who was chosen: ${JSON.stringify(sent)}`);
    const [map] = Object.values(resolved.attachments);
    check(map.filename.includes('map') && map.size === 10, `and the file: ${JSON.stringify(map)}`);
    await app.gone('filling');
    ok('one of each is filled in and sent');

    // One inside another, what's missing, and back.
    await app.click('message-box');
    await app.type('/admin');
    await app.key('Down');
    await app.key('Tab');
    await app.place('asked name');
    await rest(200);
    await app.key('Return');
    await app.place('command-trouble');
    check(!ran('admin').length, 'nothing is sent as long as something is missing');
    await app.type('Cooks');
    await app.gone('command-trouble');
    await app.key('Return');
    await until('it to be sent', () => ran('admin').length === 1);
    const [group] = ran('admin')[0].data.options;
    check(group.name === 'role' && group.options[0].name === 'add' && group.options[0].options[0].value === 'Cooks', 'it says which it was');
    ok('one inside another');

    // A bot that says nothing, and one that asks for more.
    await app.gone('filling');
    await command('silent');
    await app.key('Return');
    await app.place('command-trouble');
    await app.picture(join(out, 'silent.png'));
    await app.key('Escape');
    await app.gone('filling');
    await command('form');
    await app.click('run-command');
    await app.place('field What');
    await app.gone('filling');
    await app.key('Escape');
    await app.gone('dialog');
    ok('without an answer it stays, and a form opens');

    // For a message and for somebody.
    await menu();
    await app.click('Quote');
    await until('it to be run on it', () => ran('Quote').length === 1);
    const target = ran('Quote')[0].data;
    check(target.resolved.messages[target.target_id].content === 'Quote me on this', 'it was that message');
    await rest(300);
    await menu();
    await app.click('Silent');
    await app.place('said');
    await app.click(`member ${ben.name}`);
    await app.click('app Greet');
    await until('it to be run on them', () => ran('Greet').length === 1);
    check(Number(ran('Greet')[0].data.target_id) === ben.id, 'it was them');
    await app.click('app Silent');
    await app.place('trouble');
    await app.key('Escape');
    ok("in a message's menu and on a card");
  });
} finally {
  for (const socket of sockets) socket.close();
  await portal.close();
  await today.close();
}
