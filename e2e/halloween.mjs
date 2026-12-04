// The Halloween theme's decorations (halloween.css, Themes in docs/client.md): the bird's witch hat
// (clear of the rail's top, also in a short window, turning with it), candy-corn unread pips on
// the rail and in the channel list, the New line and day separators dripping in the unread
// orange, slime-green bubbling typing dots; desktop and phone. Checks the decorations are drawn
// (computed styles, the hat over the bird) and shoots each screen. (The speaking ring's glow is
// one CSS rule on .user-avatar.speaking; e2e/voice.mjs covers when the ring shows.)
//   node e2e/serve.mjs &   then   node e2e/halloween.mjs [screenshot dir]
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
  await api(b, 'POST', `/channels/${general.id}/messages`, { content: 'Pumpkins are carved, rate them' });
  await api(alice.page, 'POST', `/channels/${general.id}/messages`, { content: 'The drips are a nice touch' });

  // Other guilds for the rail: mentions and unread (candy corn).
  const other = async (owner, name, content) => {
    const g = await api(owner.page, 'POST', '/guilds', { name });
    const id = g.id ?? g.guild?.id;
    const inv = await api(owner.page, 'POST', `/guilds/${id}/invites`, {});
    await api(alice.page, 'POST', `/invites/${inv.code}`);
    const ch = (await api(owner.page, 'GET', `/guilds/${id}`)).channels.find((c) => c.name === 'general');
    return { id, ch, post: () => api(owner.page, 'POST', `/channels/${ch.id}/messages`, { content }) };
  };
  const gifts = await other(bob, 'Haunted House', `<@${alice.id}> your turn to pick`);
  const pixel = await other(bob, 'Pixel Club', 'New palette is in');
  const film = await other(carol, 'Film Club', 'Friday film?');
  const ski = await other(carol, 'Costume Club', `<@${alice.id}> did you book?`);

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
  await carol.page.keyboard.type('Happy Halloween!');
  await carol.page.keyboard.press('Enter');

  for (const device of ['desktop', 'phone']) {
    const phone = device === 'phone';
    console.log(`${device}:`);
    const context = await browser.newContext(phone ? { ...devices['Pixel 7'] } : { viewport: { width: 1280, height: 800 } });
    // Seasonal themes off: in December they'd switch it to Christmas on the first load.
    await context.addInitScript(() => { try { localStorage.setItem('theme', 'halloween'); localStorage.setItem('seasonalThemesOff', '1'); } catch { /* no storage */ } });
    const p = await context.newPage();
    await p.goto(`${BASE}/`);
    await p.fill('input[placeholder="Username"]', alice.name);
    await p.fill('input[placeholder="Password"]', alice.password);
    await p.keyboard.press('Enter');
    await p.waitForSelector('#dm-main, .dm-sidebar', { timeout: 30000 });
    check(await p.evaluate(() => document.documentElement.dataset.theme) === 'halloween', 'Halloween theme on');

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
        // The hat's top: 85.95% of the box's width above its middle (halloween.css).
        const hatTop = box.top + box.height / 2 - 0.8595 * box.width - rail.top;
        return { image: s.backgroundImage, width: parseFloat(s.width), height: parseFloat(s.height), birdWidth: box.width, hatTop };
      });
      // Vite inlines the small SVG as a data URL.
      check(/logo-halloween-hat|svg/.test(hat.image), 'the bird wears the witch hat');
      check(Math.abs(hat.width - hat.birdWidth) < 1 && Math.abs(hat.birdWidth - 34) < 0.5, `the hat is as wide as the 34px bird (${hat.width.toFixed(1)} / ${hat.birdWidth})`);
      check(hat.hatTop >= 2.5, `the hat is clear of the rail's top (${hat.hatTop.toFixed(1)}px)`);
      // Candy corn and drips.
      await p.waitForSelector('.guild-channel.unread');
      const looks = await p.evaluate(() => {
        const cs = (el, pseudo) => (el ? getComputedStyle(el, pseudo) : null);
        const mask = (st) => (st ? (st.maskImage || st.webkitMaskImage || '') : '');
        const line = document.querySelector('.new-divider-line:nth-last-child(2)');
        const day = document.querySelector('.day-divider');
        const unread = getComputedStyle(document.documentElement).getPropertyValue('--vc-unread').trim();
        const probe = document.createElement('span');
        probe.style.color = unread;
        document.body.append(probe);
        const unreadRgb = getComputedStyle(probe).color;
        probe.remove();
        return {
          railPip: cs(document.querySelector('.nav-item:not(.active) .dot.visible'))?.backgroundImage ?? '',
          openPip: cs(document.querySelector('.nav-item.active .dot'))?.backgroundImage ?? '',
          channelPip: cs(document.querySelector('.guild-channel.unread'), '::before').backgroundImage,
          drips: (mask(cs(line, '::after')).match(/url\(/g) || []).length,
          lineColour: cs(line).backgroundColor,
          pill: cs(document.querySelector('.new-divider-pill')).backgroundColor,
          dayDrips: day ? (mask(cs(day, '::before')).match(/url\(/g) || []).length : -1,
          dayColour: day ? cs(day).color : '',
          unreadRgb,
        };
      });
      check(looks.railPip.includes('linear-gradient') && looks.openPip.includes('linear-gradient'), "the rail's pips (unread and open) are candy corn");
      check(looks.channelPip.includes('linear-gradient'), 'an unread channel is candy corn');
      check(looks.drips === 5, `the New line has five drips (${looks.drips})`);
      check(looks.lineColour === looks.unreadRgb && looks.pill === looks.unreadRgb, `the New line and its pill are the unread orange (${looks.lineColour})`);
      check(looks.dayDrips === 3, `a day separator half has three drips (${looks.dayDrips})`);
      check(looks.dayColour === looks.unreadRgb, 'the day separator is the unread orange');
      if (dir) await p.screenshot({ path: `${dir}/halloween-desktop-guild.png` });
      if (dir) await p.locator('.new-divider').screenshot({ path: `${dir}/halloween-new-line.png` });
      if (dir) await p.locator('.day-divider').first().screenshot({ path: `${dir}/halloween-day-line.png` }).catch(() => {});
      // A short window: the rail overflows and scrolls, and its first slot must keep the
      // headers' height (it used to shrink to the bird, pushing the hat off the top).
      await p.setViewportSize({ width: 1078, height: 360 });
      await p.waitForTimeout(400);
      const short = await p.evaluate(() => {
        const rail = document.querySelector('.sidebar');
        const box = rail.querySelector(':scope > .nav-item:first-child .rail-bird').getBoundingClientRect();
        return { overflows: rail.scrollHeight > rail.clientHeight, hatTop: box.top + box.height / 2 - 0.8595 * box.width - rail.getBoundingClientRect().top };
      });
      check(short.overflows && short.hatTop >= 2.5, `in a short window the hat still clears the rail's top (${short.hatTop.toFixed(1)}px, rail scrolls: ${short.overflows})`);
      if (dir) await p.screenshot({ path: `${dir}/halloween-desktop-short.png` });
      await p.setViewportSize({ width: 1280, height: 800 });
      if (dir) await p.locator('.sidebar').screenshot({ path: `${dir}/halloween-desktop-rail.png` });

      // Bob typing: slime-green bubbles.
      await b.goto(`${BASE}/guild/${guildId}/${general.id}`);
      await b.waitForSelector('#dm-input');
      await b.click('#dm-input');
      await b.keyboard.type('on my way', { delay: 60 });
      await p.waitForSelector('.typing-dots span', { timeout: 10000 });
      await p.waitForTimeout(500);
      const dots = await p.evaluate(() => {
        const span = getComputedStyle(document.querySelector('.typing-dots span'));
        const probe = document.createElement('span');
        probe.style.color = getComputedStyle(document.documentElement).getPropertyValue('--vc-online').trim();
        document.body.append(probe);
        const online = getComputedStyle(probe).color;
        probe.remove();
        return { colour: span.backgroundColor, online, animation: span.animationName };
      });
      check(dots.colour === dots.online && dots.animation === 'halloween-bubble', `the typing dots are bubbling slime (${dots.colour}, ${dots.animation})`);
      if (dir) await p.screenshot({ path: `${dir}/halloween-desktop-typing.png` });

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
      if (dir) await p.screenshot({ path: `${dir}/halloween-desktop-dm.png` });
    } else {
      if (dir) await p.screenshot({ path: `${dir}/halloween-phone-chat.png` });
      await p.goBack().catch(() => {});
      await p.waitForTimeout(1000);
      if (dir) await p.screenshot({ path: `${dir}/halloween-phone-list.png` });
    }
    await context.close();
  }
} finally {
  await browser.close();
}
console.log(failed ? `halloween: ${failed} FAILED` : 'halloween: all ok');
process.exit(failed ? 1 : 0);
