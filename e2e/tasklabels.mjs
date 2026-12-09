// Labels on list channels' tasks in a real browser: Alice makes labels from a task's details
// (create by typing, tick to apply, edit name and colour, delete), Bob sees them live on the
// board; rows show up to three beside the title then "+N" (the title shortens first, nothing
// spills out of its row), the toolbar's label filter, every theme (the chips' text must stay
// readable on their tint), and a phone (labels and due date on a second line).
//   node e2e/serve.mjs &   then   node e2e/tasklabels.mjs [screenshot dir]
import { launchChrome, signUp, copyLogin, devices, BASE } from './helpers.mjs';

const shots = process.argv[2];
const shot = async (page, name) => {
  if (shots) await page.screenshot({ path: `${shots}/${name}.png` });
};
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];

// The app's own calls, as the page makes them (its login cookie and session).
const call = (page, method, path, body) => page.evaluate(async ([m, p, b]) => {
  const res = await fetch(`/api${p}`, {
    method: m,
    headers: { 'Content-Type': 'application/json', 'X-Voicaw-Session': JSON.parse(localStorage.getItem('login')).sid },
    body: b ? JSON.stringify(b) : undefined,
  });
  if (!res.ok) throw new Error(`${m} ${p}: ${res.status} ${await res.text()}`);
  return res.json();
}, [method, path, body]);

// WCAG contrast of each chip's text on what's behind it (its tint over the row's background).
const chipContrasts = (page) => page.$$eval('.task-row .task-label', (chips) => {
  // rgb()/rgba() in 0–255, or color(srgb r g b / a) in 0–1 (what color-mix() computes to).
  const rgb = (s) => {
    const n = s.replace(/^color\(srgb/, '').match(/[\d.]+/g).map(Number);
    if (!s.startsWith('color(')) return n;
    return [n[0] * 255, n[1] * 255, n[2] * 255, ...(n.length > 3 ? [n[3]] : [])];
  };
  const lum = ([r, g, b]) => {
    const f = (c) => { const v = c / 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
    return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
  };
  const behind = (el) => {
    for (let e = el.parentElement; e; e = e.parentElement) {
      const c = rgb(getComputedStyle(e).backgroundColor);
      if (c.length < 4 || c[3] > 0) return c.slice(0, 3);
    }
    return [255, 255, 255];
  };
  return chips.map((chip) => {
    const style = getComputedStyle(chip);
    const bg = rgb(style.backgroundColor);
    const under = behind(chip);
    const a = bg[3] ?? 1;
    const mixed = [0, 1, 2].map((i) => bg[i] * a + under[i] * (1 - a));
    const fg = rgb(style.color).slice(0, 3);
    const [l1, l2] = [lum(fg), lum(mixed)].sort((x, y) => y - x);
    return { name: chip.textContent, ratio: (l1 + 0.05) / (l2 + 0.05) };
  });
});

// Anything in a row wider than the row itself, or labels sitting on top of the meta.
const rowProblems = (page) => page.$$eval('.task-row-main', (rows) => rows.flatMap((row) => {
  const box = row.getBoundingClientRect();
  const out = [];
  for (const el of row.querySelectorAll('.task-labels, .task-meta, .task-title')) {
    const r = el.getBoundingClientRect();
    if (r.width && (r.right > box.right + 0.5 || r.left < box.left - 0.5)) {
      const w = (sel) => Math.round(row.querySelector(sel)?.getBoundingClientRect().width ?? -1);
      out.push(`${el.className} outside "${row.textContent.slice(0, 30)}" (row ${Math.round(box.width)}, group ${w('.task-title-group')}, title ${w('.task-title')}, labels ${w('.task-labels')})`);
    }
  }
  const labels = row.querySelector('.task-title-group .task-labels')?.getBoundingClientRect();
  const meta = row.querySelector('.task-meta')?.getBoundingClientRect();
  if (labels && meta && meta.width && labels.right > meta.left && Math.abs(labels.top - meta.top) < 8) out.push(`labels overlap the meta in "${row.textContent.slice(0, 30)}"`);
  return out;
}));

const browser = await launchChrome();
const pages = [];
try {
  const alice = await signUp(browser, 'alice');
  const bob = await signUp(browser, 'bob');
  const a = alice.page;
  const b = bob.page;
  pages.push(['alice', a], ['bob', b]);
  await a.setViewportSize({ width: 1400, height: 900 });

  const guild = await call(a, 'POST', '/guilds', { name: 'Studio' });
  const invite = await call(a, 'POST', `/guilds/${guild.id}/invites`);
  await call(b, 'POST', `/invites/${invite.code}`);
  const board = await call(a, 'POST', `/guilds/${guild.id}/channels`, { name: 'Roadmap', type: 'list' });
  const ship = await call(a, 'POST', `/channels/${board.id}/tasks`, { title: 'Ship the new onboarding', dueDate: '2030-12-12' });
  await call(a, 'POST', `/channels/${board.id}/tasks`, { title: 'Write the welcome copy', parentId: ship.id });
  const crash = await call(a, 'POST', `/channels/${board.id}/tasks`, { title: 'Fix the sign-up crash on Android', parentId: ship.id, dueDate: '2020-01-01' });
  const reader = await call(a, 'POST', `/channels/${board.id}/tasks`, { title: 'Dark mode for the EPUB reader' });
  const long = await call(a, 'POST', `/channels/${board.id}/tasks`, { title: 'A very long task title that has to give way to its labels when the board gets narrow, as it does here' });
  await call(a, 'POST', `/channels/${board.id}/tasks`, { title: 'Reply to the beta testers' });

  const url = `${BASE}/guild/${guild.id}/${board.id}`;
  await a.goto(url);
  await b.goto(url);
  await a.waitForSelector('.task-board');
  await b.waitForSelector('.task-board');

  // Labels from a task's details: type a new name, Enter creates and applies it.
  await a.click(`[data-task-row] .task-title:text-is("Ship the new onboarding")`);
  await a.waitForSelector('aside.task-detail');
  for (const name of ['Feature', 'Design']) {
    await a.click('button[aria-label="Add labels"]');
    await a.fill('input[aria-label="Find or create a label"]', name);
    await a.press('input[aria-label="Find or create a label"]', 'Enter');
    await a.waitForSelector(`.task-label-field-row .task-label:has-text("${name}")`);
    await a.keyboard.press('Escape');
    await a.waitForSelector('.task-label-picker', { state: 'detached' });
  }
  await b.waitForSelector('[data-task-row]:has-text("Ship the new onboarding") .task-label:has-text("Design")');
  console.log('labels created from the details, applied, live for bob');

  // The picker, open with its create row.
  await a.click('button[aria-label="Add labels"]');
  await a.fill('input[aria-label="Find or create a label"]', 'Research');
  await shot(a, 'picker-create');
  const pickerBox = await a.locator('.task-label-picker').boundingBox();
  const panelBox = await a.locator('aside.task-detail').boundingBox();
  if (pickerBox.x < panelBox.x - 0.5 || pickerBox.x + pickerBox.width > panelBox.x + panelBox.width + 0.5) {
    throw new Error(`picker (${pickerBox.x}–${pickerBox.x + pickerBox.width}) leaves the panel (${panelBox.x}–${panelBox.x + panelBox.width})`);
  }
  await a.fill('input[aria-label="Find or create a label"]', '');

  // Edit a label: name and colour, for everyone.
  await a.click('button[aria-label="Edit Design"]');
  await a.fill('.task-label-editor input.form-control', 'UX');
  await a.click('.task-label-swatch[aria-label="#e91e63"]');
  await shot(a, 'picker-edit');
  await a.click('.task-label-editor button[type="submit"]');
  await b.waitForSelector('[data-task-row] .task-label:has-text("UX")');
  const pink = await b.$eval('[data-task-row] .task-label:has-text("UX")', (el) => el.style.getPropertyValue('--task-label'));
  if (pink !== '#e91e63') throw new Error(`renamed label is ${pink}, not #e91e63`);
  await a.keyboard.press('Escape');
  console.log('label renamed and recoloured, live for bob');

  // More labels through the API, for the board's looks.
  const ids = {};
  for (const [name, color] of [['Bug', 0xe74c3c], ['Urgent', 0xe67e22], ['Backend', 0x1abc9c], ['Docs', 0x95a5a6], ['Yellow', 0xf1c40f], ['Grey', 0x607d8b]]) {
    ids[name] = (await call(a, 'POST', `/channels/${board.id}/task-labels`, { name, color })).id;
  }
  const labels = await call(a, 'GET', `/channels/${board.id}/task-labels`);
  const id = (name) => labels.find((l) => l.name === name).id;
  await call(a, 'PATCH', `/tasks/${crash.id}`, { labelIds: [id('Bug'), id('Urgent')] });
  await call(a, 'PATCH', `/tasks/${reader.id}`, { labelIds: [id('UX'), id('Feature'), id('Backend'), id('Yellow')] });
  await call(a, 'PATCH', `/tasks/${long.id}`, { labelIds: [id('Docs'), id('Grey')] });
  await a.waitForSelector('[data-task-row]:has-text("EPUB") .task-label-more');
  const shown = await a.$$eval('[data-task-row]:has-text("EPUB") .task-title-group .task-label', (els) => els.map((e) => e.textContent));
  if (shown.join() !== 'Backend,Feature,UX') throw new Error(`EPUB row shows ${shown}`);
  console.log('rows: up to three labels by name, then +1');

  // Every theme: readable chips, nothing out of its row.
  for (const theme of THEMES) {
    await a.evaluate((th) => localStorage.setItem('theme', th), theme);
    await a.reload();
    await a.waitForSelector('[data-task-row] .task-label');
    const low = (await chipContrasts(a)).filter((c) => c.ratio < 4.5);
    if (low.length) throw new Error(`${theme}: chips under 4.5:1: ${low.map((c) => `${c.name} ${c.ratio.toFixed(2)}`).join(', ')}`);
    const problems = await rowProblems(a);
    if (problems.length) throw new Error(`${theme}: ${problems.join('; ')}`);
    await shot(a, `board-${theme}`);
  }
  await a.evaluate(() => localStorage.setItem('theme', 'dark'));
  await a.reload();
  await a.waitForSelector('[data-task-row] .task-label');
  console.log(`every theme (${THEMES.join(', ')}): chips readable, rows tidy`);

  // Narrow: the long title shortens, its labels stay whole.
  await a.setViewportSize({ width: 1000, height: 800 });
  await a.waitForTimeout(200);
  const narrow = await a.$eval('[data-task-row]:has-text("A very long") .task-row-main', (row) => {
    const title = row.querySelector('.task-title');
    return { cut: title.scrollWidth > title.clientWidth, labels: [...row.querySelectorAll('.task-label')].map((l) => l.scrollWidth <= l.clientWidth + 1) };
  });
  if (!narrow.cut || narrow.labels.includes(false)) throw new Error(`narrow board: ${JSON.stringify(narrow)}`);
  const narrowProblems = await rowProblems(a);
  if (narrowProblems.length) throw new Error(`narrow: ${narrowProblems.join('; ')}`);
  await shot(a, 'board-narrow');
  await a.setViewportSize({ width: 1400, height: 900 });
  console.log('narrow: the long title shortens, labels stay whole');

  // The filter: Bug alone shows the crash under its (dimmed) parent.
  await a.click('.task-label-filter-button');
  await a.click('.task-label-filter-menu .task-label-option:has-text("Bug")');
  await a.waitForFunction(() => document.querySelectorAll('[data-task-row]').length === 2);
  const dimmed = await a.$eval('[data-task-row]:has-text("Ship the new onboarding")', (el) => el.classList.contains('dimmed'));
  if (!dimmed) throw new Error('the parent of a match is not dimmed');
  await shot(a, 'filter');
  await a.click('.task-label-filter-clear');
  await a.waitForFunction(() => document.querySelectorAll('[data-task-row]').length === 6);
  await a.keyboard.press('Escape');
  console.log('label filter: matches and their parents, cleared');

  // Deleting a label asks, and takes it off every task, for everyone.
  await a.click(`[data-task-row] .task-title:text-is("Fix the sign-up crash on Android")`);
  await a.click('button[aria-label="Add labels"]');
  await a.click('button[aria-label="Edit Urgent"]');
  await a.click('.task-label-delete');
  await a.click('.vc-dialog button.btn-danger');
  await b.waitForFunction(() => ![...document.querySelectorAll('.task-label')].some((l) => l.textContent === 'Urgent'));
  await a.keyboard.press('Escape');
  console.log('deleted label gone from every task, live for bob');

  // A phone: labels and the due date on a second line under the title.
  const phone = await browser.newContext({ ...devices['Pixel 7'] });
  const p = await phone.newPage();
  await p.goto(`${BASE}/`);
  await copyLogin(a, p);
  await p.goto(url);
  await p.waitForSelector('.task-row-sub .task-label');
  const subs = await p.$$eval('.task-row-main', (rows) => rows.map((row) => {
    const title = row.querySelector('.task-title').getBoundingClientRect();
    const sub = row.querySelector('.task-row-sub');
    const box = row.getBoundingClientRect();
    if (!sub) return { below: true, inside: true };
    const s = sub.getBoundingClientRect();
    const within = [...sub.children].every((c) => c.getBoundingClientRect().right <= box.right + 0.5);
    return { below: s.top >= title.bottom - 1, inside: within, chips: sub.querySelectorAll('.task-label').length };
  }));
  if (subs.some((s) => !s.below || !s.inside || s.chips > 2)) throw new Error(`phone rows: ${JSON.stringify(subs)}`);
  await shot(p, 'phone-board');
  await p.click(`[data-task-row] .task-title:text-is("Dark mode for the EPUB reader")`);
  await p.waitForSelector('aside.task-detail');
  await p.click('button[aria-label="Add labels"]');
  await p.waitForSelector('.task-label-picker');
  const phonePicker = await p.locator('.task-label-picker').boundingBox();
  if (phonePicker.x + phonePicker.width > p.viewportSize().width) throw new Error('the phone picker is wider than the screen');
  await shot(p, 'phone-picker');
  console.log('phone: second line with up to two labels and the due date; picker fits');

  console.log('task labels e2e: ok');
} catch (err) {
  console.error('task labels e2e: FAILED', err.message.split('\n').slice(0, 3).join('\n'));
  for (const [name, page] of pages) await shot(page, `failed-${name}`).catch(() => {});
  process.exitCode = 1;
} finally {
  await browser.close();
}
