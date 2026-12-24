// The keys push to talk and shortcuts can use today, for desktop/src/keys.rs: node native/vectors/keys.mjs
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { load } from './app.mjs';

const { PUSH_TO_TALK_KEYS, acceleratorFromEvent } = await load(['voice/pushToTalkKeys', 'utils/desktop']);
// Its numbers are what keyboards send, after an 0xE0 for some. Read, not loaded: that would look for a screen.
const hook = readFileSync(createRequire(import.meta.url).resolve('uiohook-napi/dist/index.js'), 'utf8');
const UiohookKey = Object.fromEntries([...hook.slice(hook.indexOf('UiohookKey = {')).matchAll(/^\s+'?(\w+)'?: (0x\w+|\d+),?/gm)].map(([, name, number]) => [name, Number(number)]));
const SIDES = { ControlLeft: 'Ctrl', ControlRight: 'CtrlRight', AltLeft: 'Alt', ShiftLeft: 'Shift', MetaLeft: 'Meta' };
const sent = (name) => {
  const number = UiohookKey[SIDES[name] ?? name.replace(/^(Key|Digit)/, '')];
  return number === undefined ? null : number > 0xff ? 0xe000 | (number & 0xff) : number;
};
const KEYS = { Space: ' ', ArrowUp: 'ArrowUp', PageDown: 'PageDown', Enter: 'Enter', Tab: 'Tab', Escape: 'Escape', Delete: 'Delete', Insert: 'Insert', Backspace: 'Backspace', Home: 'Home', End: 'End' };
const events = [
  ...PUSH_TO_TALK_KEYS.filter((code) => /^(Key|Digit|Numpad\d|F\d)/.test(code)).map((code) => [code, code]), ...Object.entries(KEYS),
];
writeFileSync(new URL('data/keys.json', import.meta.url), `${JSON.stringify({
  hold: Object.fromEntries(PUSH_TO_TALK_KEYS.map((name) => [name, sent(name)])),
  shortcuts: events.map(([code, key], n) => [code, acceleratorFromEvent({ code, key, ctrlKey: true, shiftKey: n % 2 === 0, altKey: false, metaKey: false }, 'linux')]),
}, null, 1)}\n`);
