// Guild Settings → Roles, beside today's app, as somebody who isn't the owner. Needs cargo build -p voicaw-app -p voicaw-decoder
// --features voicaw-app/drive
//   node compare/guild-roles.mjs <folder for pictures> [themes, or all] [--pictures | --acting]
import { mkdirSync, mkdtempSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { WEB, asked, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-guild-roles-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); };
const today = await startToday();
const { signUp } = await import('../../e2e/helpers.mjs');

try {
  const [ann, ben] = await Promise.all(['ann', 'ben'].map((name) => signUp(today.browser, name)));
  const { page } = ben;
  const anns = (method, path, body) => asked(ann.page, method, path, body);
  const { id: guild } = await anns('POST', 'guilds', { name: 'Club' });
  const { code } = await anns('POST', `guilds/${guild}/invites`, {});
  await asked(page, 'POST', `invites/${code}`);
  const layout = () => anns('GET', `guilds/${guild}`);
  const roles = async () => (await layout()).roles;
  const called = async (name) => (await roles()).find((it) => it.name === name);
  const order = async () => (await roles()).map((it) => it.name).join();
  const { channels: [general] } = await layout();
  // ben may change channels and roles, and nothing more than everybody.
  const role = async (name, more) => (await anns('POST', `guilds/${guild}/roles`, { name, ...more })).id;
  await role('Admins', { color: 0xe74c3c });
  const mods = await role('Mods', { permissions: (1 << 4) | (1 << 5) });
  await role('Cooks', { color: 0xe67e22, hoist: true, permissions: 1 << 8 });
  await role('Bakers', { color: 0x123456 });
  await anns('PUT', `guilds/${guild}/members/${ben.id}/roles`, { roleIds: [mods] });
  ok('a guild with roles');

  /** What's seen for each picture: which role, whether it's changed, and whether to go to the end. */
  const SEEN = { first: ['Cooks'], changed: ['Cooks', true], end: ['Cooks', false, true], own: ['Bakers'], locked: ['Admins'], everyone: ['@everyone'] };
  const drawn = async (theme) => {
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    await page.goto(`${WEB}/guild/${guild}/${general.id}`);
    await page.click('.guild-header-button');
    await page.click('.guild-menu-item:has-text("Guild Settings")');
    await page.waitForSelector('.roles-settings');
    for (const [what, [name, changes, toEnd]] of Object.entries(SEEN)) {
      await page.click(`.roles-list-select:has-text("${name}")`);
      if (changes) await page.click('.role-toggle:has-text("Allow anyone to") input');
      await page.locator('.guild-settings-page').evaluate((it, end) => { it.scrollTop = end ? 99999 : 0; }, toEnd ?? false);
      await page.mouse.move(1080, 700);
      await rest(500);
      await page.screenshot({ path: join(out, `${what}-${theme}-today.png`) });
      await page.locator('.guild-settings-page').evaluate((it) => { it.scrollTop = 0; });
      if (changes) await page.click('.role-toggle:has-text("Allow anyone to") input');
    }
  };

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':87', theme: themes[0] }, async (first, { between, mine, start }) => {
    let app = first;
    await app.place('name');
    await app.click('name');
    await app.type(ben.name);
    await app.click('password');
    await app.type(ben.password);
    await app.key('Return');
    const goes = async () => {
      await app.click('guild Club');
      await app.place('channel general');
      await rest(400);
      await app.click('guild-head');
      await app.place('Guild Settings');
      await rest(300);
      await app.click('Guild Settings');
      await app.place('create-role');
      await rest(300);
    };
    // Once the button is drawn as one that can be pressed, and then until it's answered.
    const saves = async () => { await rest(400); await app.click('save-role'); await rest(400); };
    const wheels = async (by) => { for (let at = 0; at < 8; at += 1) await app.wheel('settings-page', by); await rest(500); };
    const seen = async (theme) => {
      await goes();
      for (const [what, [name, changes, toEnd]] of Object.entries(SEEN)) {
        await app.click(`role ${name}`);
        await rest(200);
        if (changes) await app.click('mentionable');
        if (toEnd) await wheels(12);
        await app.move([1080, 732]);
        await rest(500);
        await app.picture(join(out, `${what}-${theme}-native.png`), { moves: true });
        if (toEnd) await wheels(-12);
        if (changes) await app.click('reset-role');
      }
    };
    if (!process.argv.includes('--acting')) {
      await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
      for (const theme of themes) {
        if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
        await Promise.all([drawn(theme), seen(theme)]);
        for (const what of Object.keys(SEEN)) {
          const [native, now] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
          execFileSync('mogrify', ['-crop', `${SIZE.width}x${HEIGHT}+0+32`, '+repage', native]);
          console.log(`  ${what} ${theme}: ${sideBySide(native, now, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
        }
      }
    }
    if (process.argv.includes('--pictures')) return;

    if (process.argv.includes('--acting')) await goes();
    await app.click('create-role');
    await app.place('role new role');
    await until('the new one to be picked', () => app.has('role-up') && app.has('delete-role'));
    await rest(500);
    await app.click('role-name');
    await app.key('ctrl+a');
    await app.type('Waiters');
    await app.click('colour #e91e63');
    await app.click('hoist');
    await app.click('mentionable');
    await saves();
    await app.place('role Waiters');
    const made = await called('Waiters');
    check(made.color === 0xe91e63 && made.hoist && made.mentionable, 'as it was filled in');
    ok('a role made and changed');

    // Nothing that ben may not do: kicking, but channels.
    const ticks = async (name) => {
      for (let at = 0; at < 60 && (await app.place(name))[1] > 560; at += 1) { await app.wheel('settings-page', 1); await rest(220); }
      // It glides.
      await rest(400);
      await app.click(name);
    };
    await ticks('MANAGE_CHANNELS');
    await ticks('CREATE_INVITE');
    await ticks('KICK_MEMBERS');
    await saves();
    await until('what it allows', async () => (await called('Waiters')).permissions === ((1 << 4) | (1 << 7)));
    await wheels(-12);
    await app.click('role Cooks');
    await ticks('KICK_MEMBERS');
    await saves();
    await until('less', async () => (await called('Cooks')).permissions === 0);
    await wheels(-12);
    ok('it allows what they may do themselves, and can be allowed less');

    await app.click('role Waiters');
    await until('its arrows', async () => {
      const [[, line, , high], [, arrow]] = [await app.place('role Waiters'), await app.place('role-up')];
      return arrow > line && arrow < line + high;
    });
    await app.click('role-up');
    await until('one up', async () => (await order()) === 'Admins,Mods,Cooks,Waiters,Bakers,@everyone');
    await rest(400);
    await app.click('role-down');
    await until('one down', async () => (await order()) === 'Admins,Mods,Cooks,Bakers,Waiters,@everyone');
    await rest(400);
    await app.drag('role Waiters', 'role Cooks');
    await until('dragged', async () => (await order()) === 'Admins,Mods,Waiters,Cooks,Bakers,@everyone');
    await rest(400);
    await app.drag('role Waiters', 'role Admins');
    await app.drag('role Admins', 'role Bakers');
    await rest(600);
    check((await order()) === 'Admins,Mods,Waiters,Cooks,Bakers,@everyone', 'not over their own, nor another of those');
    ok('up, down, dragged');

    await app.click('role Cooks');
    await app.click('role-name');
    await app.type(' and more');
    await app.click('hoist');
    await app.click('reset-role');
    await rest(300);
    await app.click('role Bakers');
    await app.click('role Cooks');
    await rest(300);
    await app.click('role-name');
    await app.key('ctrl+a');
    await app.type('  ');
    await saves();
    await rest(600);
    check((await called('Cooks')).hoist, 'nothing was saved');
    await app.click('reset-role');
    // Somebody else changes it meanwhile.
    await anns('PATCH', `guilds/${guild}/roles/${(await called('Cooks')).id}`, { name: 'Chefs' });
    await app.place('role Chefs');
    await app.click('colour custom');
    await app.place('colour-square');
    await app.click('colour-code');
    await app.key('ctrl+a');
    await app.type('#00ff80');
    await saves();
    await until('its own colour', async () => (await called('Chefs'))?.color === 0x00ff80);
    ok('as it was again, and a colour of its own');

    await between.close();
    await app.click('delete-role');
    await app.place('trouble');
    await app.picture(join(out, 'refused.png'), { moves: true });
    await between.open();
    await rest(2500);
    await app.click('delete-role');
    await app.gone('role Chefs');
    check(!await called('Chefs'), 'it is gone');
    await app.click('role Admins');
    await rest(300);
    check(!app.has('delete-role') && !app.has('save-role') && !app.has('role-up'), 'it is locked');
    ok('deleted, once the server was there');
  });
} finally {
  await today.close();
}
