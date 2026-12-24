// Checks the driver itself: node native/compare/driven.mjs [picture.png]
// (after: cargo build --features drive --examples)
import { startNative, until } from './drive.mjs';

const app = await startNative({ program: 'examples/driven' });
try {
  const state = (wanted) => until(wanted, () => app.log().trimEnd().endsWith(`state ${wanted}`))
    .catch((error) => { throw new Error(`${error.message}; the app says:\n${app.log().slice(-600)}`); });
  await app.click('button');
  await state('1 0 ""');
  await app.place('once');
  await app.click('button', 3);
  await state('1 1 ""');
  await app.doubleClick('button');
  await state('3 1 ""');
  await app.gone('once');
  await app.type('Hello, World! (50% @ #1)');
  await app.key('ctrl+a');
  await app.key('Left');
  await state('3 1 "Hello, World! (50% @ #1)<ctrl-a><left>"');
  const before = (await app.place('last row'))[1];
  await app.wheel([100, 200], 3);
  await until('the list to scroll', async () => (await app.place('last row'))[1] < before);
  if (process.argv[2]) await app.picture(process.argv[2]);
  console.log('driven: all good');
} finally {
  await app.close();
}
