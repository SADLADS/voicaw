// A chat with somebody and one's own notes: who's over it, somebody who's blocked or gone, a key that changed, with the real
// program against today's server, beside today's app. Needs cargo build -p voicaw-app --features drive
//   node compare/direct.mjs <folder for pictures> [themes, or all]
// Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others (e2e/README.md).
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { WEB, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-direct-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const themes = process.argv[3] === 'all' ? THEMES : process.argv.slice(3).length ? process.argv.slice(3) : ['dark', 'light'];
/** The page beside the list, in the window under its title bar. */
const PART = { x: 340, y: 0, width: SIZE.width - 340, height: SIZE.height - 32 };
const ok = (what) => console.log(`  ok   ${what}`);
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const today = await startToday();
const { devices, makeFriends, openChat, send, signUp } = await import('../../e2e/helpers.mjs');

const asked = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const answer = await fetch(`/api/${path}`, { method, headers: { 'Content-Type': 'application/json', 'X-Voicaw-Session': JSON.parse(localStorage.getItem('login')).sid }, body: body && JSON.stringify(body) });
  if (!answer.ok) throw new Error(`${path}: ${answer.status} ${await answer.text()}`);
  return answer.json().catch(() => null);
}, [method, path, body]);

try {
  const [ann, ben, cat, dan, eve, fay] = await Promise.all(['ann', 'ben', 'cat', 'dan', 'eve', 'fay'].map((name) => (name === 'eve' ? signUp(today.browser, name, devices['Pixel 7']) : signUp(today.browser, name))));
  await makeFriends(ann, ben, cat, dan, eve, fay);
  const LONG = 'W'.repeat(32);
  await asked(fay.page, 'PUT', 'profile', { displayName: LONG });
  for (const [one, ...said] of [
    [fay, 'Off I go'],
    [eve, 'Hello from eve'],
    [dan, 'Goodbye'],
    [cat, 'Buy my things', 'Really', 'They are cheap'],
    [ben, 'Is anybody here?', 'We could go **swimming**', `See ${WEB}/dm/notes`],
  ]) {
    await openChat(one.page, ann.id);
    for (const text of said) await send(one.page, text);
  }
  const { page } = ann;
  await openChat(page, ben.id);
  await send(page, 'I am, and I would');
  await openChat(page, eve.id);
  await rest(500);
  await page.goto(`${WEB}/dm/friends`);
  await asked(page, 'PUT', `blocks/${cat.id}`);
  await Promise.all([dan, fay].map((one) => one.page.context().close()));
  ok('some people, and what they said');

  /** What the server says of eve's keys from now on, to today's app and to this one. And dan's gone. */
  const keys = { today: 'own', native: 'own' };
  const change = (whose) => (path, said) => {
    if (path.includes('/link-rules')) Object.assign(said, { enabled: true, etag: 'one', list: { v: 1, rules: [{ p: 'spy', h: ['a.test'] }] } });
    if (!path.endsWith('/dms-list')) return;
    const [of, from] = [eve, cat].map(({ id }) => said.find((one) => one.id === Number(id)));
    if (keys[whose] === 'another') for (const key of ['identity_key', 'encryption_key', 'encryption_key_signature']) of[key] = from[key];
    if (keys[whose] === 'unsigned') of.encryption_key_signature = from.encryption_key_signature;
    said.find((one) => one.id === Number(dan.id)).deleted_at = 1700000000;
  };
  await page.route('**/api/dms-list', async (route) => {
    const answer = await route.fetch();
    const said = await answer.json();
    change('today')('/dms-list', said);
    await route.fulfill({ response: answer, json: said });
  });
  // Its call isn't there yet.
  const hides = '.chat-recipient-header .chat-call-button:not(.pins-button) { display: none !important; } .pins-button { margin-left: auto !important; }';
  const pages = [
    ['ben', `/dm/${ben.id}`, '.message-scroller :text("I would")'],
    ['blocked', `/dm/${cat.id}`, '.blocked-message'],
    ['gone', `/dm/${dan.id}`, '.composer-locked'],
    ['away', `/dm/${fay.id}`, '.chat-recipient-status'],
    ['notes', '/dm/notes', '#dm-input'],
    ['changed', `/dm/${eve.id}`, '.contact-key-warning button'],
    ['unsigned', `/dm/${eve.id}`, '.contact-key-warning'],
  ];
  const keysFor = (what) => ({ changed: 'another', unsigned: 'unsigned' })[what] ?? 'own';
  await page.setViewportSize({ width: SIZE.width, height: PART.height });
  const drawn = async () => {
    for (const theme of themes) {
      await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
      for (const [what, path, there] of pages) {
        keys.today = keysFor(what);
        await page.goto(`${WEB}${path}`);
        await page.waitForSelector(there);
        await page.addStyleTag({ content: hides });
        await page.mouse.move(5, 5);
        await rest(700);
        await page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: PART });
      }
    }
    keys.today = 'own';
    await page.goto(`${WEB}/privacy`);
  };

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':98', theme: themes[0], change: change('native') }, async (app, { between, mine, start }) => {
    const row = (one) => `row ${one.name ?? one}`;
    const heard = (page, words) => page.waitForSelector(`.message-scroller :text("${words}")`, { timeout: 10000 });
    const is = (what, check) => until(what, () => check(between.told.presence ?? {}));
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');

    // Somebody whose key's known, for later.
    await app.click(row(eve));
    await app.place('message-box');
    await is("the server to know that eve's chat is open", (it) => it.visible && it.chatId === String(eve.id));
    // Both at once: nobody writes anything meanwhile.
    const drawing = drawn();
    for (const theme of themes) {
      if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
      for (const [what, name] of [['ben', row(ben)], ['blocked', row(cat)], ['gone', row(dan)], ['away', row(LONG)], ['notes', 'row Notes']]) {
        await app.click(name);
        await app.move([5, 60]);
        await rest(1000);
        await app.picture(join(out, `${what}-${theme}-native.png`), { moves: true });
      }
      for (const what of ['changed', 'unsigned']) {
        keys.native = keysFor(what);
        app = await start();
        await app.click(row(eve));
        await app.place('key-warning');
        await app.move([5, 60]);
        await rest(300);
        await app.picture(join(out, `${what}-${theme}-native.png`));
      }
      keys.native = 'own';
    }
    await drawing;
    for (const theme of themes) {
      for (const [what] of pages) {
        const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
        execFileSync('mogrify', ['-crop', `${PART.width}x${PART.height}+${PART.x}+32`, '+repage', native]);
        console.log(`  ${what} ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
      }
    }
    mine.wear(themes[0]);
    app = await start();

    await app.click(row(ben));
    await app.place('message-box');
    await is("and then ben's", (it) => it.chatId === String(ben.id));
    ok('the server knows which chat is open');
    await rest(800);
    await app.type('Straight away');
    await app.key('Return');
    await openChat(ben.page, ann.id);
    await heard(ben.page, 'Straight away');
    ok('the keyboard is in the message box at once, and what is written there arrives');

    // What's typed waits in each.
    await app.type('half a');
    await app.click(row(eve));
    await rest(500);
    await app.type('For eve');
    await app.key('Return');
    // She's the first in the list now.
    await rest(700);
    await app.click(row(ben));
    await rest(500);
    await app.type(' thought');
    await app.key('Return');
    await heard(ben.page, 'half a thought');
    await openChat(eve.page, ann.id);
    await heard(eve.page, 'For eve');
    ok('what was typed is still there, and goes to whom it was for');
    await send(ben.page, 'Something new');
    await until('it to be marked as read', async () => (await asked(page, 'GET', 'dm-get-unread')).length === 0);
    ok('what comes while a chat is open is read');

    await app.click(row(cat));
    await app.place('unblock');
    if (app.has('message-box')) throw new Error("Not so: nobody can write to somebody who's blocked");
    await app.click('unhide');
    await rest(500);
    await app.picture(join(out, 'unhidden.png'));
    await app.click('unblock');
    await app.place('message-box');
    await app.gone('unblock');
    await rest(300);
    await app.type('Hello again');
    await app.key('Return');
    await openChat(cat.page, ann.id);
    await heard(cat.page, 'Hello again');
    ok('unblocked, and written to at once');
    await asked(page, 'PUT', `blocks/${cat.id}`);
    await app.place('unblock');
    await app.gone('message-box');
    ok('blocked somewhere else: closed here too');
    await app.click(row(dan));
    await until('the box to go', () => !app.has('message-box') && !app.has('unblock'));
    ok("nothing can be written to somebody who's gone");

    await app.click('row Notes');
    await app.place('message-box');
    await rest(500);
    await app.type('Only for me');
    await app.key('Return');
    await page.goto(`${WEB}/dm/notes`);
    await heard(page, 'Only for me');
    ok('notes');
    await page.goto(`${WEB}/privacy`);

    // A link to a page of the app's own, and a message sent on to somebody else.
    await app.click(row(ben));
    await app.place('message-box');
    await send(ben.page, `http://127.0.0.1:${between.port}/dm/notes`);
    await rest(1000);
    const last = [450, 634];
    await app.click(last);
    await is('the notes', (it) => it.chatId === String(ann.id));
    await app.click(row(ben));
    await app.place('message-box');
    await send(ben.page, 'Tell eve');
    await rest(1000);
    await app.move(last);
    await app.click('send-on');
    await app.place('search');
    await app.picture(join(out, 'forward.png'));
    await app.type(eve.name);
    await app.key('Tab');
    await app.key('Return');
    await app.place('onward');
    await is("eve's chat", (it) => it.chatId === String(eve.id));
    await app.click('message-box');
    await app.type('From ben');
    await app.key('Return');
    await heard(eve.page, 'Tell eve');
    await heard(eve.page, 'From ben');
    ok("a link to one's notes opens them, and a message is sent on to somebody else");

    // Pasted links lose their tracking once that's chosen: at first by our own rules, then by the server's list too.
    const pastes = async (link, becomes) => {
      await app.click(row(ben));
      // The box there is may still be the last chat's.
      await rest(700);
      await app.click('message-box');
      await app.type(link);
      for (const key of ['ctrl+a', 'ctrl+x', 'ctrl+v']) await app.key(key);
      await app.key('Return');
      await heard(ben.page, becomes);
    };
    await pastes('https://a.test/one?id=1&utm_source=x&spy=2', 'https://a.test/one?id=1&utm_source=x&spy=2');
    mine.wear(themes[0], { privacy: { clean_links: true } });
    app = await start();
    await pastes('https://a.test/two?id=1&utm_source=x&spy=2', 'https://a.test/two?id=1&spy=2');
    await rest(500);
    await pastes('https://a.test/three?id=1&utm_source=x&spy=2', 'https://a.test/three?id=1');
    mine.wear(themes[0]);
    ok("pasted links lose their tracking, by our own rules and the server's");

    // The server gives another key.
    keys.native = 'unsigned';
    app = await start();
    await app.click(row(eve));
    await app.place('key-warning');
    if (app.has('message-box')) throw new Error('Not so: nothing is written with a key like that');
    if (app.has('accept')) throw new Error("Not so: a key that isn't signed can't be accepted");
    keys.native = 'another';
    app = await start();
    await app.click(row(eve));
    await app.click('accept');
    await app.place('message-box');
    await app.gone('key-warning');
    app = await start();
    await app.click(row(eve));
    await app.place('message-box');
    ok('a changed key: nothing before it is accepted, and only once; one that is not signed never');
    keys.native = 'own';

    // Without the server, what's kept can be read.
    app = await start();
    await app.click(row(ben));
    await app.place('message-box');
    await rest(1000);
    await between.close();
    app = await start();
    await app.click(row(ben));
    await rest(1500);
    if (app.has('message-box')) throw new Error("Not so: nothing can be written without the server");
    await app.picture(join(out, 'kept.png'));
    await between.open();
    // It was open already, so the row has the keyboard.
    await app.click('message-box');
    await rest(500);
    await app.type('Back again');
    await app.key('Return');
    await heard(ben.page, 'Back again');
    ok('without the server it can be read, and written in as soon as it is back');
  });
} finally {
  await today.close();
}
console.log(`Pictures in ${out}`);
