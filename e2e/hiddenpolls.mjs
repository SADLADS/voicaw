// Polls with hidden results in a real browser: "Hidden results" in the dialog (locked when
// editing); until it closes nobody, its author included, sees more than how many people voted
// (no Show results, no bars, no voters), your own vote marked; everyone gets the results, with
// who voted, at the end. An encrypted DM (phone), and a guild channel, where the votes don't
// even reach the others' browsers until then; changing an answer drops every vote.
//   node e2e/serve.mjs &   then   node e2e/hiddenpolls.mjs [screenshot dir]
import { launchChrome, signUp, openChat, devices, BASE } from './helpers.mjs';

const shots = process.argv[2];
const shot = async (page, name) => {
  if (shots) await page.screenshot({ path: `${shots}/${name}.png` });
};
const press = (page, locator) => (page.context()._options?.hasTouch ? locator.tap() : locator.click());
const pollOf = (page, question) => page.locator(`.poll:has(.poll-question:text-is("${question}"))`);
const row = (page, question, text) => pollOf(page, question).locator(`.poll-option-row:has(.poll-option-text:text-matches("^${text}"))`);
const footer = (page, question, text) => pollOf(page, question).locator(`.poll-status:has-text("${text}")`).waitFor({ timeout: 10000 });
const check = (ok, what) => {
  if (!ok) throw new Error(what);
};

async function createHiddenPoll(page, question, answers, name) {
  await page.click('.attach-button');
  await page.click('.composer-add-item:has-text("Create poll")');
  await page.fill('#poll-question', question);
  for (let i = 0; i < answers.length; i++) await page.fill(`textarea[aria-label="Answer ${i + 1}"]`, answers[i]);
  const box = page.locator('.vc-dialog label:has-text("Hidden results") input');
  await box.check();
  await box.scrollIntoViewIfNeeded();
  if (name) await shot(page, name);
  await page.click('.vc-dialog button:has-text("Post")');
  await page.waitForSelector('.vc-dialog', { state: 'detached' });
}

async function vote(page, question, text) {
  await pollOf(page, question).waitFor({ timeout: 10000 });
  await press(page, row(page, question, text).locator('.poll-option'));
  await press(page, pollOf(page, question).locator('button:text-is("Vote")'));
  await pollOf(page, question).locator('button:text-is("Remove vote")').waitFor({ timeout: 10000 });
}

// Nothing of the results to be seen.
async function checkHidden(page, question, who) {
  const card = pollOf(page, question);
  check(!(await card.locator('.poll-count, .poll-bar, .leading, .poll-option.result, button:text-is("Show results")').count()), `${who} can see results`);
  check(!/%|\d votes?/.test(await card.textContent()), `${who} sees a count of votes`);
}

async function endPoll(page, question) {
  await press(page, pollOf(page, question).locator('button:text-is("End poll")'));
  await page.click('.vc-dialog button.btn-danger:has-text("End poll")');
}

const browser = await launchChrome();
try {
  const alice = await signUp(browser, 'alice');
  const bob = await signUp(browser, 'bob', { ...devices['Pixel 7'] });
  const [a, b] = [alice.page, bob.page];
  await openChat(a, bob.id);
  await openChat(b, alice.id);

  // ---- An encrypted DM ----
  await createHiddenPoll(a, 'Dinner?', ['Pizza', 'Soup'], '1-dialog');
  await vote(b, 'Dinner?', 'Soup');
  await footer(a, 'Dinner?', '1 person has voted');
  await footer(b, 'Dinner?', '1 person has voted');
  await checkHidden(a, 'Dinner?', 'the author');
  await checkHidden(b, 'Dinner?', 'a voter');
  check(await row(b, 'Dinner?', 'Soup').locator('.poll-option.mine .poll-mine-mark').count(), 'own vote not marked');
  await shot(a, '2-author-before-voting');
  await shot(b, '3-voted-phone');
  // Takes it back, and picks the other.
  await press(b, pollOf(b, 'Dinner?').locator('button:text-is("Remove vote")'));
  await footer(a, 'Dinner?', '0 people have voted');
  await vote(b, 'Dinner?', 'Pizza');
  await endPoll(a, 'Dinner?');
  for (const page of [a, b]) {
    await footer(page, 'Dinner?', '1 vote');
    await row(page, 'Dinner?', 'Pizza').locator('.poll-count:has-text("1 vote · 100%")').waitFor();
  }
  console.log('DM: only the number of voters until the author ends it, then the results');

  // ---- A guild channel ----
  const guild = await a.evaluate(async () => {
    const h = { 'X-Voicaw-Session': JSON.parse(localStorage.getItem('login')).sid, 'Content-Type': 'application/json' };
    const g = await (await fetch('/api/guilds', { method: 'POST', headers: h, body: JSON.stringify({ name: 'Hidden polls' }) })).json();
    const invite = await (await fetch(`/api/guilds/${g.id}/invites`, { method: 'POST', headers: h, body: '{}' })).json();
    return { id: g.id, channel: g.channels[0].id, code: invite.code };
  });
  await b.evaluate(async (code) => {
    await fetch(`/api/invites/${code}`, { method: 'POST', headers: { 'X-Voicaw-Session': JSON.parse(localStorage.getItem('login')).sid } });
  }, guild.code);
  const frames = [];
  a.on('websocket', (ws) => ws.on('framereceived', ({ payload }) => frames.push(String(payload))));
  for (const page of [a, b]) {
    await page.goto(`${BASE}/guild/${guild.id}/${guild.channel}`);
    await page.waitForSelector('#dm-input');
  }
  await createHiddenPoll(a, 'Games?', ['Chess', 'Go']);
  await vote(b, 'Games?', 'Go');
  await footer(a, 'Games?', '1 person has voted');
  await checkHidden(a, 'Games?', 'the author');
  check(frames.some((f) => f.includes('guild_poll_voters')), 'the number of voters did not come live');
  check(!frames.some((f) => f.includes('guild_reaction_add')), "Bob's vote reached Alice's browser");
  // Kept over a reload, for both.
  await Promise.all([a.reload(), b.reload()]);
  await footer(a, 'Games?', '1 person has voted');
  await row(b, 'Games?', 'Go').locator('.poll-option.mine').waitFor({ timeout: 10000 });
  console.log("guild: the author's browser only gets the number of voters");

  // Changing an answer drops every vote (the dialog says so); hidden stays locked.
  const message = a.locator('.each-dm-message-wrapper:has(.poll-question:text-is("Games?"))');
  await message.hover();
  await message.locator('button:has(svg[data-icon="pen-to-square"])').click();
  const box = a.locator('.vc-dialog label:has-text("Hidden results") input');
  check(await box.isChecked() && await box.isDisabled(), 'Hidden results can be changed');
  await a.fill('textarea[aria-label="Answer 1"]', 'Chess960');
  await a.waitForSelector('text=changing or removing an answer removes every vote');
  await shot(a, '4-edit');
  await a.click('.vc-dialog button:has-text("Save")');
  await footer(a, 'Games?', '0 people have voted');
  await pollOf(b, 'Games?').locator('button:text-is("Vote")').waitFor({ timeout: 10000 });
  console.log('guild: changing an answer drops every vote');

  await vote(a, 'Games?', 'Go');
  await vote(b, 'Games?', 'Chess960');
  await footer(a, 'Games?', '2 people have voted');
  for (const theme of ['light', 'slack', 'halloween']) {
    await a.evaluate((name) => { document.documentElement.dataset.theme = name; }, theme);
    await shot(a, `5-voted-${theme}`);
  }
  await endPoll(a, 'Games?');
  for (const page of [a, b]) {
    await footer(page, 'Games?', '2 votes');
    await row(page, 'Games?', 'Go').locator('.poll-count:has-text("50%")').waitFor({ timeout: 10000 });
    await page.locator('.poll-end:has-text("a draw between")').last().waitFor({ timeout: 10000 });
  }
  // Who voted for what is there now.
  await row(a, 'Games?', 'Chess960').locator('.poll-option').click();
  await a.waitForSelector(`.poll-voters-list:has-text("${bob.name}")`);
  await shot(a, '6-voters');
  await shot(b, '7-results-phone');
  console.log('guild: once ended everyone gets the results, and who voted for what');
  console.log('all good');
} finally {
  await browser.close();
}
