// The Christmas theme's decorations (christmas.css, Themes in docs/client.md): the bird's Santa hat
// (clear of the rail's top, turning with it), fairy lights for unread markers on the rail and in the channel list, a
// garland for the New line, lights for the typing dots, baubles for mention counts (ruby and gold),
// coloured channel icons, candy-cane unread pips; desktop and phone. Checks the decorations are drawn (computed styles,
// the hat over the bird) and shoots each screen.
//   node e2e/serve.mjs &   then   node e2e/christmas.mjs [screenshot dir]
import { mkdirSync } from 'node:fs';
import { launchChrome, signUp, openChat, devices, BASE } from './helpers.mjs';

const dir = process.argv[2];
if (dir) mkdirSync(dir, { recursive: true });

const api = (page, method, path, body) => page.evaluate(async ([m, p, b]) => {
  const res = await fetch(`/api${p}`, {
    method: m,
    headers: { 'Content-Type': 'application/json', 'X-Voicaw-Session': JSON.parse(localStorage.getItem('login')).sid },
    body: b ? JSON.stringify(b) : undefined,
  });
  if (!res.ok) throw new Error(`${m} ${p}: ${res.status}`);
  return res.status === 204 ? null : res.json();
}, [method, path, body]);

let failed = 0;
const check = (ok, what) => {
  console.log(`  ${ok ? 'ok' : 'FAILED'}: ${what}`);
  if (!ok) failed += 1;
};

const browser = await launchChrome();
try {
  const alice = await signUp(browser, 'alice');
  const bob = await signUp(browser, 'bob');
  const carol = await signUp(browser, 'carol');
  const b = bob.page;

  // Alice's guild: #general (read, then more: the New line), #clips (unread), #gift-swap (a
  // mention), #music, and two voice channels.
  const guild = await api(alice.page, 'POST', '/guilds', { name: 'Late Night Crew' });
  const guildId = guild.id ?? guild.guild?.id;
  const invite = await api(alice.page, 'POST', `/guilds/${guildId}/invites`, {});
  await api(b, 'POST', `/invites/${invite.code}`);
  for (const [name, type] of [['clips', 'text'], ['gift-swap', 'text'], ['music', 'text'], ['Fireplace', 'voice'], ['Lounge', 'voice']]) {
    await api(alice.page, 'POST', `/guilds/${guildId}/channels`, { name, type });
  }
  const layout = await api(alice.page, 'GET', `/guilds/${guildId}`);
  const channel = (name) => layout.channels.find((c) => c.name.toLowerCase() === name.toLowerCase());
  const general = channel('general');
  await api(b, 'POST', `/channels/${general.id}/messages`, { content: 'Decorations are up in the guild, rate them' });
  await api(alice.page, 'POST', `/channels/${general.id}/messages`, { content: 'The lights are a massive upgrade' });

  // Other guilds for the rail: a mention (a bauble), two unread (lights).
  const other = async (owner, name, content) => {
    const g = await api(owner.page, 'POST', '/guilds', { name });
    const id = g.id ?? g.guild?.id;
    const inv = await api(owner.page, 'POST', `/guilds/${id}/invites`, {});
    await api(alice.page, 'POST', `/invites/${inv.code}`);
    const ch = (await api(owner.page, 'GET', `/guilds/${id}`)).channels.find((c) => c.name === 'general');
    return { id, ch, post: () => api(owner.page, 'POST', `/channels/${ch.id}/messages`, { content }) };
  };
  const gifts = await other(bob, 'Gift Swap', `<@${alice.id}> your turn to pick`);
  const pixel = await other(bob, 'Pixel Club', 'New palette is in');
  const film = await other(carol, 'Film Club', 'Friday film?');
  const ski = await other(carol, 'Ski Trip', `<@${alice.id}> did you book?`);

  // Alice reads #general on her own page, then everything else arrives.
  await alice.page.goto(`${BASE}/guild/${guildId}/${general.id}`);
  await alice.page.waitForSelector('#dm-input');
  await alice.page.waitForTimeout(800);
  await alice.page.context().close();
  await api(b, 'POST', `/channels/${general.id}/messages`, { content: `<@${alice.id}> are we still doing the watch party on the 23rd?` });
  await api(b, 'POST', `/channels/${general.id}/messages`, { content: 'Fireplace channel, 8pm, bring snacks' });
  await api(b, 'POST', `/channels/${channel('clips').id}/messages`, { content: 'look at this one' });
  await api(b, 'POST', `/channels/${channel('gift-swap').id}/messages`, { content: `<@${alice.id}> wishlist?` });
  await api(b, 'POST', `/channels/${channel('gift-swap').id}/messages`, { content: `<@${alice.id}> hello?` });
  for (const g of [gifts, pixel, film, ski]) await g.post();
  await openChat(carol.page, alice.id);
  await carol.page.click('#dm-input');
  await carol.page.keyboard.type('Merry Christmas!');
  await carol.page.keyboard.press('Enter');

  for (const device of ['desktop', 'phone']) {
    const phone = device === 'phone';
    console.log(`${device}:`);
    const context = await browser.newContext(phone ? { ...devices['Pixel 7'] } : { viewport: { width: 1280, height: 800 } });
    await context.addInitScript(() => { try { localStorage.setItem('theme', 'christmas'); } catch { /* no storage */ } });
    const p = await context.newPage();
    await p.goto(`${BASE}/`);
    await p.fill('input[placeholder="Username"]', alice.name);
    await p.fill('input[placeholder="Password"]', alice.password);
    await p.keyboard.press('Enter');
    await p.waitForSelector('#dm-main, .dm-sidebar', { timeout: 30000 });
    check(await p.evaluate(() => document.documentElement.dataset.theme) === 'christmas', 'Christmas theme on');

    await p.goto(`${BASE}/guild/${guildId}/${general.id}`);
    // The computer read #general first, so the phone has no New line.
    await p.waitForSelector(phone ? '#dm-input' : '.new-divider', { timeout: 15000 });
    await p.waitForTimeout(800);

    if (!phone) {
      // The hat: over the bird, sharing its box's left edge, taller than it, the hat's picture.
      const hat = await p.evaluate(() => {
        const bird = document.querySelector('.sidebar > .nav-item:first-child .rail-bird');
        const s = getComputedStyle(bird, '::after');
        const box = bird.getBoundingClientRect();
        const rail = document.querySelector('.sidebar').getBoundingClientRect();
        // The hat's top: 68.12% of the box's width above its middle (christmas.css).
        const hatTop = box.top + box.height / 2 - 0.6812 * box.width - rail.top;
        return { image: s.backgroundImage, width: parseFloat(s.width), height: parseFloat(s.height), birdWidth: box.width, hatTop };
      });
      // Vite inlines the small SVG as a data URL.
      check(/logo-christmas-hat|svg/.test(hat.image), 'the bird wears the hat');
      check(Math.abs(hat.width - hat.birdWidth * 1.1144) < 1, `the hat is 111% of the bird's box (${hat.width.toFixed(1)} / ${hat.birdWidth})`);
      check(hat.hatTop >= 2.5, `the hat is clear of the rail's top (${hat.hatTop.toFixed(1)}px)`);
      // Lights and baubles.
      await p.waitForSelector('.guild-channel.unread');
      const looks = await p.evaluate(() => {
        const bg = (el, pseudo) => (el ? getComputedStyle(el, pseudo).backgroundImage : '');
        return {
          railPip: bg(document.querySelector('.nav-item:not(.active) .dot.visible')),
          openPip: bg(document.querySelector('.nav-item.active .dot')),
          channelLight: bg(document.querySelector('.guild-channel.unread'), '::before'),
          bauble: bg(document.querySelector('.guild-channel .mention-badge')),
          railBauble: bg(document.querySelector('.rail-mention-badge')),
          garland: bg(document.querySelector('.new-divider-line')),
          tag: bg(document.querySelector('.new-divider-pill'), '::before'),
          day: bg(document.querySelector('.day-divider'), '::before'),
          dayMirrored: (() => { const d = document.querySelector('.day-divider'); return d ? getComputedStyle(d, '::before').transform : ''; })(),
          icons: [...document.querySelectorAll('.guild-channel .guild-channel-icon')].map((i) => getComputedStyle(i).color),
        };
      });
      check(looks.railPip.includes('repeating-linear-gradient') && looks.openPip.includes('repeating-linear-gradient'), "the rail's pips (unread and open) are candy cane");
      check(looks.channelLight.includes('repeating-linear-gradient'), 'an unread channel is candy cane');
      check(looks.bauble.includes('radial-gradient') && looks.railBauble.includes('radial-gradient'), 'mention counts are baubles');
      check(looks.garland.includes('svg'), 'the New line is a garland');
      check(looks.tag.includes('linear-gradient'), 'the NEW pill is a gift tag');
      check(looks.day.includes('svg') && looks.dayMirrored.startsWith('matrix(-1'), 'the day separator is the same garland, its left half mirrored');
      check(new Set(looks.icons).size >= 4, `channel icons in the lights' colours (${new Set(looks.icons).size} colours)`);
      if (dir) await p.screenshot({ path: `${dir}/christmas-desktop-guild.png` });
      if (dir) await p.locator('.new-divider').screenshot({ path: `${dir}/christmas-new-line.png` });
      if (dir) await p.locator('.day-divider').first().screenshot({ path: `${dir}/christmas-day-line.png` }).catch(() => {});
      // A short window: the rail overflows and scrolls, and its first slot must keep the
      // headers' height (it used to shrink to the bird, pushing the hat off the top).
      await p.setViewportSize({ width: 1078, height: 360 });
      await p.waitForTimeout(400);
      const short = await p.evaluate(() => {
        const rail = document.querySelector('.sidebar');
        const box = rail.querySelector(':scope > .nav-item:first-child .rail-bird').getBoundingClientRect();
        return { overflows: rail.scrollHeight > rail.clientHeight, hatTop: box.top + box.height / 2 - 0.6812 * box.width - rail.getBoundingClientRect().top };
      });
      check(short.overflows && short.hatTop >= 2.5, `in a short window the hat still clears the rail's top (${short.hatTop.toFixed(1)}px, rail scrolls: ${short.overflows})`);
      if (dir) await p.screenshot({ path: `${dir}/christmas-desktop-short.png` });
      await p.setViewportSize({ width: 1280, height: 800 });
      if (dir) await p.locator('.sidebar').screenshot({ path: `${dir}/christmas-desktop-rail.png` });

      // Bob typing: three lights.
      await b.goto(`${BASE}/guild/${guildId}/${general.id}`);
      await b.waitForSelector('#dm-input');
      await b.click('#dm-input');
      await b.keyboard.type('on my way', { delay: 60 });
      await p.waitForSelector('.typing-dots span', { timeout: 10000 });
      await p.waitForTimeout(500);
      check((await p.evaluate(() => getComputedStyle(document.querySelector('.typing-dots span')).backgroundImage)).includes('radial-gradient'), 'the typing dots are lights');
      if (dir) await p.screenshot({ path: `${dir}/christmas-desktop-typing.png` });

      // In a DM the bird turns: the hat turns with it.
      await p.click('.rail-bird');
      await p.waitForSelector('#dm-main, .dm-sidebar');
      await p.waitForSelector('.rail-bird');
      await p.waitForTimeout(1200);
      // The rail re-renders as the chats load: wait for the turned bird rather than reading it once.
      const turned = await p.waitForFunction(() => {
        const bird = document.querySelector('.rail-bird');
        const logo = bird?.querySelector('.rail-logo');
        // In the DMs the bird faces left (not .turned): the hat's turn must match the bird's.
        return logo && !logo.classList.contains('turned') && getComputedStyle(bird, '::after').transform === getComputedStyle(logo).transform;
      }, null, { timeout: 10000 }).then(() => true, () => false);
      check(turned, 'the hat turns with the bird');
      if (dir) await p.screenshot({ path: `${dir}/christmas-desktop-dm.png` });
    } else {
      if (dir) await p.screenshot({ path: `${dir}/christmas-phone-chat.png` });
      await p.goBack().catch(() => {});
      await p.waitForTimeout(1000);
      if (dir) await p.screenshot({ path: `${dir}/christmas-phone-list.png` });
    }
    await context.close();
  }
} finally {
  await browser.close();
}
console.log(failed ? `christmas: ${failed} FAILED` : 'christmas: all ok');
process.exit(failed ? 1 : 0);
