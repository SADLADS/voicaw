// What a screen reader gets of the message box and of a message, over the accessibility bus as Orca does, in a session of its own:
// node native/compare/spoken.mjs (after: cargo build --features drive --example box --example formatted; needs at-spi2-core and its
// Python binding, gir1.2-atspi-2.0)
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { createInterface } from 'node:readline';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { startNative, until } from './drive.mjs';

const native = fileURLToPath(new URL('..', import.meta.url));
const folder = mkdtempSync(join(tmpdir(), 'voicaw-spoken-'));
const texts = [
  'Hi <@7>, one two\nsecond line <:cat:12> end',
  'The quick brown fox jumps over the lazy dog, then it goes back home to sleep for a while and wakes up again.',
  'abc שלום def',
  '',
];
writeFileSync(join(folder, 'texts.json'), JSON.stringify(texts));

const children = [];
const start = (program, args, env) => {
  const child = spawn(program, args, { env, stdio: ['pipe', 'pipe', process.env.LOUD ? 'inherit' : 'ignore'] });
  children.push(child);
  return child;
};
let wrong = 0;
const same = (what, ours, wanted) => {
  if (JSON.stringify(ours) === JSON.stringify(wanted)) return;
  wrong += 1;
  console.log(`${what}\n  wanted ${JSON.stringify(wanted)}\n  got    ${JSON.stringify(ours)}`);
};
let app;
try {
  // Nothing of the computer's own session, and none of its settings.
  const own = { ...process.env, GSETTINGS_BACKEND: 'memory', XDG_RUNTIME_DIR: folder, DISPLAY: process.env.DRIVE_DISPLAY ?? ':87' };
  delete own.AT_SPI_BUS_ADDRESS;
  const bus = start('dbus-daemon', [`--config-file=${native}/desktop/tests/bus/bus.conf`, '--nofork', '--print-address=1'], own);
  const [address] = await once(createInterface({ input: bus.stdout }), 'line');
  own.DBUS_SESSION_BUS_ADDRESS = address;
  app = await startNative({
    program: 'examples/box',
    args: [join(folder, 'texts.json')],
    size: { width: 500, height: 260 },
    env: { DBUS_SESSION_BUS_ADDRESS: address, XDG_RUNTIME_DIR: folder },
    // Before the app, which asks once; after the screen, which it leaves its address on.
    first: async () => { start('/usr/libexec/at-spi-bus-launcher', ['--launch-immediately', '--a11y=1', '--screen-reader=1'], own); },
  });
  const reader = start('python3', [join(native, 'compare/spoken.py')], own);
  const answers = createInterface({ input: reader.stdout })[Symbol.asyncIterator]();
  const ask = async (...command) => {
    reader.stdin.write(`${JSON.stringify(command)}\n`);
    const { value, done } = await answers.next();
    if (done) throw new Error('The reader ended');
    return JSON.parse(value);
  };
  await until('the box to be there', async () => ask('look'));

  await app.key('F5');
  let box = await ask('look');
  const first = 'Hi @Ann Smith, one two\nsecond line :cat: end';
  same('the text', box.text, first);
  same('what it is', [box.name, box.role, box.focused, box.lines], ['Message', 'entry', true, true]);
  same('the cursor at the end', box.caret, first.length);
  await app.key('ctrl+Home');
  await ask('heard');
  await app.key('Right');
  box = await ask('look');
  same('the cursor moved', box.caret, 1);
  same('a letter, a word and a line', [box.char, box.word, box.line], ['i', 'Hi ', 'Hi @Ann Smith, one two\n']);
  same('a move is told of', (await ask('heard')).filter(([kind]) => kind.includes('caret')).map(([, at]) => at), [1]);
  for (let i = 0; i < 3; i += 1) await app.key('Right');
  // The first step onto it selects it, as in today's.
  box = await ask('look');
  same('a mention in one step', [box.caret, box.selected], ['Hi @Ann Smith'.length, [[3, 'Hi @Ann Smith'.length]]]);
  await app.key('Right');
  same('past the mention', (await ask('look')).selected, []);
  await app.key('shift+End');
  same('a selection', (await ask('look')).selected, [['Hi @Ann Smith'.length, 'Hi @Ann Smith, one two'.length]]);
  await ask('caret', first.indexOf('line'));
  await app.type('X');
  same('put where it was asked to be', (await ask('look')).text, first.replace('line', 'Xline'));
  await ask('heard');
  await app.type('yz');
  const typed = (await ask('heard')).filter(([kind]) => kind.startsWith('object:text-changed:insert')).map(([, , , text]) => text);
  same('what was typed is told of', typed.join(''), 'yz');
  await ask('select', 0, 2);
  same('selected as asked', (await ask('look')).selected, [[0, 2]]);
  await app.type('Yo');
  same('typed over it', (await ask('look')).text.slice(0, 5), 'Yo @A');

  await app.key('F5');
  box = await ask('look');
  same('several rows', box.text, texts[1]);
  await app.key('ctrl+Home');
  await app.key('Down');
  const second = await ask('look');
  if (!(second.caret > 30 && texts[1].slice(second.caret).startsWith(second.line))) same('the second row is a line', second, 'one');
  // Where the row's first letter is, within a pixel or two of the box's own edge.
  if (Math.abs(second.place[0] - 28) > 2 || second.place[1] < 40 || second.place[2] < 3) same('where a letter is', second.place, [28, 52]);
  await app.key('End');
  const end = await ask('look');
  same('the end of a row', texts[1].slice(second.caret, end.caret).trimEnd(), second.line.trimEnd());

  await app.key('F5');
  same('right to left, as it is read', (await ask('look')).text, texts[2]);
  await app.key('F5');
  box = await ask('look');
  same('an empty box', [box.text, box.caret], ['', 0]);
  same('what it asks for', box.attributes['placeholder-text'], 'Send a message to Ann Smith');

  await app.close();
  app = await startNative({
    program: 'examples/formatted',
    args: ['dark', '# Title\nHi <@7> <:cat:12>, see [this](https://x.y/) ||no **way**||\n1. one\n2. two\n- three\n> said\n```js\nlet a;\nb\n```'],
    size: { width: 500, height: 400 },
    env: { DBUS_SESSION_BUS_ADDRESS: address, XDG_RUNTIME_DIR: folder },
  });
  const all = () => ask('all');
  await until('the message to be there', async () => { const now = await all(); if (now.error) throw new Error(now.error); return now.some(([, name]) => name === 'Title'); });
  const told = await all();
  same('a message', told.slice(told.findIndex(([, name]) => name === 'Title')), [
    ['heading', 'Title'],
    ['paragraph', 'Hi @Ann Smith :cat:, see this Spoiler, select to reveal'],
    ['link', 'this'],
    ['button', 'Spoiler, select to reveal'],
    ['list', ''], ['list item', ''], ['paragraph', '1. one'], ['list item', ''], ['paragraph', '2. two'],
    ['list', ''], ['list item', ''], ['paragraph', 'three'],
    ['block quote', ''], ['paragraph', 'said'],
    ['static', 'let a;\nb'], ['button', 'Copy code'],
  ]);
  await ask('press', 'this');
  await until('the link', () => app.log().includes('https://x.y/'));
} finally {
  await app?.close();
  for (const child of children.reverse()) child.kill();
  rmSync(folder, { recursive: true, force: true });
}
if (wrong) process.exitCode = 1;
else console.log('All fine.');
