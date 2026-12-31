// Three people in today's app in Chrome who are in a group, and one of whom shares a drawing with a sound instead of their screen.
import { WEB } from './today.mjs';

export const LONG = { timeout: 20000 };
/** What's shared, instead of the screen: still but for a small part, and with a sound. */
export const films = () => {
  navigator.mediaDevices.getDisplayMedia = async () => {
    const canvas = Object.assign(document.createElement('canvas'), { width: 1280, height: 720 });
    const pen = canvas.getContext('2d');
    let at = 0;
    const draws = () => {
      pen.fillStyle = '#224466'; pen.fillRect(0, 0, 1280, 720);
      pen.fillStyle = '#bb5522'; pen.fillRect(0, 360, 640, 360);
      pen.fillStyle = '#fff'; pen.font = '60px sans-serif'; pen.fillText('What is shared', 80, 120);
      at += 1; pen.fillStyle = at % 2 ? '#fff' : '#000'; pen.fillRect(1220, 0, 60, 60);
    };
    draws();
    setInterval(draws, 200);
    const sound = new AudioContext();
    const [tone, loud, all] = [sound.createOscillator(), sound.createGain(), sound.createMediaStreamDestination()];
    loud.gain.value = 0.2;
    tone.connect(loud).connect(all);
    tone.start();
    return new MediaStream([...canvas.captureStream(15).getTracks(), ...all.stream.getTracks()]);
  };
};

/** `ben` is the one who can share. */
export async function climbers(browser) {
  const { makeFriends, signUp } = await import('../../e2e/helpers.mjs');
  const [ann, ben, cat] = await Promise.all(['ann', 'ben', 'cat'].map((name) => signUp(browser, name)));
  await makeFriends(ann, ben, cat);
  await makeFriends(ben, cat);
  await ben.page.addInitScript(films);
  await ben.page.goto(`${WEB}/dm/friends`);
  await ben.page.click('button[aria-label="New group"]');
  await ben.page.fill('input[aria-label="Group name"]', 'Climbers');
  for (const other of [ann, cat]) await ben.page.check(`.user-picker-row:has-text("${other.name}") input`);
  await ben.page.click('button:has-text("Create Group")');
  await ben.page.waitForURL('**/dm/g/**');
  const url = ben.page.url();
  await cat.page.goto(url);
  return { ann, ben, cat, url };
}

export const joins = async ({ page }) => { await page.click('.incoming-call button[aria-label="Accept"], .group-call-panel button:has-text("Join call")', LONG); await page.waitForSelector('.group-call-panel .voice-view-controls', LONG); };
export const shares = async ({ page }) => {
  await page.click('.call-panel button[aria-label="Share your screen"]', LONG);
  await page.click('.go-live-dialog button:has-text("Go Live")');
  await page.waitForSelector('.call-panel button[aria-label="Stop sharing your screen"]', LONG);
};
export const camera = ({ page }) => page.click('.call-panel button[aria-label="Turn on camera"]', LONG);
export const stops = ({ page }) => page.click('.call-panel button[aria-label="Stop sharing your screen"]', LONG);
export const watched = (page) => page.evaluate(() => document.querySelector('.stream-view .stream-watchers-button')?.getAttribute('aria-label') ?? '');
