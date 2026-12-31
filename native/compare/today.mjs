// Today's app for the comparisons: e2e/serve.mjs (a throwaway API, web app and call server) on
// ports of its own, and Chrome. After it starts, import '../../e2e/helpers.mjs' for signing up etc.
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { fileURLToPath } from 'node:url';
import { BARS, SIZE, until } from './drive.mjs';

process.env.E2E_WEB_PORT ??= '5287';
process.env.E2E_API_PORT ??= '3287';
process.env.E2E_STILL ??= '1';
export const API = `http://localhost:${process.env.E2E_API_PORT}`;
export const WEB = `http://localhost:${process.env.E2E_WEB_PORT}`;

/** `args`: for Chrome. */
export async function startToday(args = []) {
  const answers = async (url) => { try { await fetch(url); return true; } catch { return false; } };
  if (await answers(WEB) || await answers(API)) throw new Error('Ports taken: set E2E_WEB_PORT and E2E_API_PORT');
  let log = '';
  const servers = spawn(process.execPath, [fileURLToPath(new URL('../../e2e/serve.mjs', import.meta.url))], { stdio: ['ignore', 'pipe', 'pipe'] });
  for (const stream of [servers.stdout, servers.stderr]) stream.on('data', (data) => { log += data; });
  let browser;
  const close = async () => {
    await browser?.close();
    if (servers.exitCode === null && servers.signalCode === null) {
      servers.kill();
      await once(servers, 'exit');
    }
  };
  try {
    await until("today's app to start", async () => {
      if (servers.exitCode !== null) throw new Error(`serve.mjs ended:\n${log.slice(-1500)}`);
      return await answers(WEB) && await answers(API);
    }, 60000);
    // Reads the ports when it's imported.
    const { launchChrome } = await import('../../e2e/helpers.mjs');
    browser = await launchChrome({ ...BARS, args });
    // A page of the size the native window has, in a theme that stays (the app picks Halloween's or
    // Christmas's itself in their months).
    const open = async (theme = 'dark', size = SIZE) => {
      const context = await browser.newContext({ viewport: size });
      await context.addInitScript((name) => {
        localStorage.setItem('seasonalThemesOff', '1');
        localStorage.setItem('theme', name);
      }, theme);
      return context.newPage();
    };
    return { browser, open, close, log: () => log };
  } catch (error) {
    await close();
    throw error;
  }
}

/** Asks the API as whoever's logged in on that page. */
export const asked = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const answer = await fetch(`/api/${path}`, { method, headers: { 'Content-Type': 'application/json', 'X-Voicaw-Session': JSON.parse(localStorage.getItem('login')).sid }, body: body && JSON.stringify(body) });
  if (!answer.ok) throw new Error(`${path}: ${answer.status} ${await answer.text()}`);
  return answer.json().catch(() => null);
}, [method, path, body]);
