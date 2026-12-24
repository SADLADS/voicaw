// Makes native/assets/icons.json: the Font Awesome icons the React app uses, by their own name, as
// [width, height, path]. Run after adding one: node native/assets/icons.mjs
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import * as solid from '@fortawesome/free-solid-svg-icons';

const src = fileURLToPath(new URL('../../client/src', import.meta.url));
const used = new Set();
for (const file of readdirSync(src, { recursive: true })) {
  if (!/\.jsx?$/.test(file) || /\.test\./.test(file)) continue;
  for (const [name] of readFileSync(join(src, file), 'utf8').matchAll(/\bfa[A-Z][A-Za-z0-9]*/g)) used.add(name);
}
const icons = {};
for (const name of [...used].sort()) {
  const found = solid[name];
  if (!found?.icon) continue;
  const [width, height, , , path] = found.icon;
  icons[found.iconName] = [width, height, path];
}
const lines = Object.keys(icons).sort().map((name) => `${JSON.stringify(name)}: ${JSON.stringify(icons[name])}`);
writeFileSync(new URL('icons.json', import.meta.url), `{\n${lines.join(',\n')}\n}\n`);
console.log(`${lines.length} icons`);
