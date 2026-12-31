// Drives the native app as a person would (real mouse and keyboard events) and photographs it, and
// photographs today's app at the same size beside it. Used by the scripts here; ../../NATIVE.md
// says when. Needs the program built with its parts' places told: cargo build --features drive.
import { spawn, execFileSync } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync } from 'node:fs';
import { once } from 'node:events';
import { createInterface } from 'node:readline';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const native = fileURLToPath(new URL('..', import.meta.url));
export const SIZE = { width: 1100, height: 750 };
/** For Chrome: Playwright leaves out its scrollbars otherwise. */
export const BARS = { ignoreDefaultArgs: ['--hide-scrollbars'] };

/** Waits until `check` gives something, or says what it was waiting for. */
export async function until(what, check, ms = 10000) {
  const end = Date.now() + ms;
  for (;;) {
    const found = await check();
    if (found) return found;
    if (Date.now() > end) throw new Error(`Waited ${ms} ms for ${what}`);
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
}

/**
 * Starts the app (or an example, `program: 'examples/gallery'`) on a screen of its own.
 * `first(display)` runs before it, once there's a screen.
 * `title` is what its window's called at first, or a list of what it may be.
 * Parts are named in Rust with `.named("...")`; `click` and the like take a name or [x, y].
 */
export async function startNative({ program = 'voicaw', args = [], env = {}, size = SIZE, title = 'Voicaw', first, display = process.env.DRIVE_DISPLAY ?? ':87' } = {}) {
  // One that a check left running would be shared without a word.
  if (existsSync(`/tmp/.X11-unix/X${display.slice(1)}`)) throw new Error(`Screen ${display} is in use: is another check running, or left over? (DRIVE_DISPLAY)`);
  const screen = spawn('Xvfb', [display, '-noreset', '-screen', '0', `${size.width}x${size.height + 200}x24`], { stdio: 'ignore' });
  const own = { ...process.env, DISPLAY: display, WAYLAND_DISPLAY: '' };
  const children = [screen];
  const close = async () => {
    for (const child of children.reverse()) {
      if (child.exitCode !== null || child.signalCode !== null) continue;
      child.kill();
      await once(child, 'exit');
    }
    rmSync(home, { recursive: true, force: true });
  };
  const home = mkdtempSync(join(tmpdir(), 'voicaw-home-'));
  const places = new Map();
  let log = '';
  try {
    await until('the screen', () => {
      if (screen.exitCode !== null) throw new Error(`No screen ${display}`);
      try { execFileSync('xwininfo', ['-root'], { env: own, stdio: 'ignore' }); return true; } catch { return false; }
    });
    await first?.(display);
    // Beside one that's in use, and not in its folder.
    const app = spawn(join(native, 'target/debug', program), args, { env: { ...own, XDG_DATA_HOME: home, VOICAW_BENCH: '1', ...env }, stdio: ['ignore', 'pipe', 'pipe'] });
    children.push(app);
    app.stderr.on('data', (data) => { log += data; });
    app.on('error', (error) => { log += error.message; });
    createInterface({ input: app.stdout }).on('line', (line) => {
      const [kind, name, ...at] = line.split('\t');
      if (kind === 'at') places.set(name, at.map(Number));
      else if (kind === 'gone') places.delete(name);
      else log += `${line}\n`;
    });
    const alive = () => {
      if (app.exitCode !== null || app.signalCode !== null) throw new Error(`The app ended:\n${log.slice(-1500)}`);
    };
    const input = spawn('python3', [join(native, 'compare/xinput.py')], { env: own, stdio: ['pipe', 'pipe', 'inherit'] });
    children.push(input);
    const answers = createInterface({ input: input.stdout })[Symbol.asyncIterator]();
    const send = async (command) => {
      alive();
      input.stdin.write(`${command}\n`);
      const { value = 'no answer' } = await answers.next();
      if (value !== 'ok') throw new Error(`${command}: ${value}`);
    };
    const place = (name) => until(`"${name}" to be on screen`, () => { alive(); return places.get(name); });
    const middle = async (target) => {
      if (Array.isArray(target)) return target.join(' ');
      const [x, y, width, height] = await place(target);
      return `${x + width / 2} ${y + height / 2}`;
    };
    // `moves`: something in it does, so no two are the same.
    const picture = async (path, { moves = false } = {}) => {
      // Drawn (the screen behind is black, which no theme is) right to the far corner, and settled:
      // two pictures the same.
      let last;
      await until('the window to settle', () => {
        alive();
        const now = execFileSync('import', ['-window', 'root', '-crop', `${size.width}x${size.height}+0+0`, '+repage', '-depth', '8', 'rgb:-'], { env: own, maxBuffer: 1 << 28 });
        const same = (moves ? last : last?.equals(now)) && now.subarray(0, 3).some(Boolean) && now.subarray(-3).some(Boolean);
        last = now;
        return same;
      });
      execFileSync('convert', ['-size', `${size.width}x${size.height}`, '-depth', '8', 'rgb:-', path], { input: last });
    };
    const isSeen = (name) => {
      try { return execFileSync('xwininfo', ['-name', name], { env: own, stdio: ['ignore', 'pipe', 'ignore'] }).includes('IsViewable'); } catch { return false; }
    };
    // It may get its next title between being seen and being found.
    await until('a window', async () => {
      alive();
      const seen = [title].flat().find(isSeen);
      if (!seen) return false;
      try { await send(`find ${seen}`); return true; } catch (error) { if (Array.isArray(title)) return false; throw error; }
    });
    await send(`size ${size.width} ${size.height}`);
    return {
      close, picture, place, display,
      gone: (name) => until(`"${name}" to go`, () => { alive(); return !places.has(name); }),
      has: (name) => places.has(name),
      log: () => log,
      move: async (target) => send(`move ${await middle(target)}`),
      click: async (target, button = 1, held = '') => send(`click ${await middle(target)} ${button} ${held}`),
      doubleClick: async (target) => send(`double ${await middle(target)}`),
      tripleClick: async (target) => send(`triple ${await middle(target)}`),
      // `held`: how long it stays there, in ms. `key`: held meanwhile.
      drag: async (from, to, held = 0, key = '') => send(`drag ${await middle(from)} ${await middle(to)} ${held} ${key}`),
      wheel: async (target, notches, held = '') => send(`wheel ${await middle(target)} ${notches} ${held}`),
      resize: ({ width, height }) => send(`size ${width} ${height}`),
      type: (text) => send(`type ${JSON.stringify(text)}`),
      key: (name) => send(`key ${name}`),
      /** A key that's held until `up`. */
      down: (name) => send(`down ${name}`),
      up: (name) => send(`up ${name}`),
      /** The mouse's button, held there until `drop`. */
      grab: async (target) => send(`grab ${await middle(target)}`),
      drop: () => send('drop'),
      /** Puts the app's window over the others, or the one that's called that. */
      front: (title = '') => send(`front ${title}`.trim()),
      /** Asks the app's window to close, or the one that's called that. */
      closes: (title = '') => send(`close ${title}`.trim()),
      /** Fails unless the mouse's pointer is hidden, or isn't. */
      hidden: (is = true) => send(`hidden ${Number(is)}`),
    };
  } catch (error) {
    await close();
    throw error;
  }
}

/**
 * Puts two pictures (native left, today's right) and what differs between them in one, and says how
 * much of the screen differs, in percent. Letters' edges always differ a little: look at it.
 */
export function sideBySide(nativePicture, todayPicture, out) {
  const difference = `${out}.difference.png`;
  let differing;
  try {
    differing = execFileSync('compare', ['-metric', 'AE', '-fuzz', '3%', nativePicture, todayPicture, difference], { stdio: ['ignore', 'pipe', 'pipe'] });
  } catch (error) {
    if (error.status !== 1) throw new Error(`compare: ${error.stderr}`);
    differing = error.stderr;
  }
  const [width, height] = execFileSync('identify', ['-format', '%w %h', nativePicture]).toString().split(' ').map(Number);
  execFileSync('convert', [nativePicture, todayPicture, difference, '+append', out]);
  execFileSync('rm', [difference]);
  return (100 * Number.parseFloat(differing.toString() || '0')) / (width * height);
}

// What was copied last.
export const clipboard = (display) => execFileSync('python3', ['-c', "import tkinter; it = tkinter.Tk(); it.withdraw(); print(it.clipboard_get(type='UTF8_STRING'), end='')"], { stdio: ['ignore', 'pipe', 'ignore'], env: { ...process.env, DISPLAY: display } }).toString();
