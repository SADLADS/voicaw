// The theme guide's colours (voicaw.com/themes/): what each colour in a theme file is for, and
// the two starter files. The values come from the app's own stylesheet, so they can't drift;
// client/src/utils/themeGuide.test.js checks that every colour the app takes is described.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const CSS = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../client/src/assets/css/voicaw.css');

export const GROUPS = [
  ['Backgrounds', 'Make the first three distinct: Voicaw tells its columns apart by these steps more than by lines.', {
    'bg-rail': 'The narrow strip of guild icons on the far left.',
    'bg-base': 'The sidebar: the list of chats or channels.',
    'bg-subtle': 'The chat itself, and most pages.',
    'bg-elevated': 'Raised things: text fields, the message box, buttons.',
    'bg-elevated-hover': 'Raised things under the pointer.',
    'bg-card': 'Cards inside messages: invites, polls, events, link previews.',
    'bg-hover': 'A row or message under the pointer.',
    popup: 'Menus and panels that open over the page.',
  }],
  ['Text and lines', '', {
    fg: 'Main text.',
    'fg-muted': 'Quieter text: times, descriptions, channels with nothing new.',
    placeholder: 'The hint inside an empty text field.',
    link: 'Links in messages.',
    'border-dark': 'Quiet lines between parts of the page.',
    'border-light': 'Stronger lines, such as outlines around fields and cards.',
  }],
  ['Accent', 'Your main colour: it marks what you can do.', {
    accent: 'Main buttons, switches and the selected theme.',
    'accent-hover': 'The same under the pointer.',
    'accent-strong': 'The same while pressed.',
    'accent-text': 'The accent used as text, such as mentions of other people.',
    'accent-soft': 'A tint behind selected rows and your own reactions.',
    'on-accent': 'Text and icons on the accent.',
  }],
  ['Attention', 'What wants your notice. The built-in dark and light themes use the bird’s yellow.', {
    action: 'The strong colour: mentions of you, and the Add Friend button.',
    'action-hover': 'The same under the pointer.',
    'action-text': 'The same used as text or an icon, such as a guild owner’s crown.',
    'action-soft': 'A tint behind messages that mention you.',
    'on-action': 'Text on the strong colour.',
    unread: 'Markers for unread chats and channels.',
    'mention-badge': 'The count of unread mentions.',
    'on-mention-badge': 'The number on that count.',
  }],
  ['Status', '', {
    online: 'Online, speaking, and other “on” signs.',
    idle: 'Idle.',
    success: 'Green buttons, such as Accept.',
    'success-hover': 'The same under the pointer.',
    warning: 'Warnings, connecting, and microphone or video problems.',
    'warning-hover': 'The same under the pointer.',
    'on-warning': 'Text on the warning colour.',
    'warning-soft': 'A tint behind warnings.',
    danger: 'Red buttons, such as Delete. Their text is white.',
    'danger-hover': 'The same under the pointer.',
    'danger-text': 'Errors and red menu items.',
    'danger-soft': 'A tint behind errors.',
  }],
  ['Spoilers and shadows', '', {
    spoiler: 'The cover over a hidden spoiler.',
    'spoiler-hover': 'The same under the pointer.',
    shadow: 'Small shadows.',
    'popup-shadow': 'The larger shadow under menus.',
  }],
  ['People in a shared document', 'Other people’s cursors when a document is edited together. Make them easy to tell apart.', {
    'collab-1': 'First colour.',
    'collab-2': 'Second colour.',
    'collab-3': 'Third colour.',
    'collab-4': 'Fourth colour.',
    'collab-5': 'Fifth colour.',
    'collab-6': 'Sixth colour.',
  }],
];

export const COLOUR_NAMES = GROUPS.flatMap(([, , colours]) => Object.keys(colours));
// As the app's customThemes.js SEE_THROUGH (the test checks).
export const SEE_THROUGH = ['accent-soft', 'action-soft', 'danger-soft', 'warning-soft', 'shadow', 'popup-shadow'];

function toHex(value) {
  const rgba = /^rgba\((\d+), (\d+), (\d+), ([\d.]+)\)$/.exec(value);
  const hex = rgba
    ? `#${[rgba[1], rgba[2], rgba[3], Math.round(rgba[4] * 255)].map((n) => Number(n).toString(16).padStart(2, '0')).join('')}`
    : value.toLowerCase();
  if (!/^#(?:[0-9a-f]{6}|[0-9a-f]{8})$/.test(hex)) throw new Error(`voicaw.css: can't read the colour ${value}`);
  return hex;
}

// Dark's or Light's colours from voicaw.css, as hex.
export function baseColours(base) {
  const css = fs.readFileSync(CSS, 'utf8');
  const start = css.indexOf(`[data-theme-preview="${base}"] {`);
  const block = css.slice(start, css.indexOf('\n}', start));
  return Object.fromEntries(COLOUR_NAMES.map((name) => {
    const value = new RegExp(`\\n\\s*--vc-${name}:\\s*([^;]+);`).exec(block)?.[1];
    if (start < 0 || !value) throw new Error(`voicaw.css: ${base} has no --vc-${name}`);
    return [name, toHex(value)];
  }));
}

// A whole theme file to start from.
export function starterFile(base) {
  const name = base === 'dark' ? 'My dark theme' : 'My light theme';
  return `${JSON.stringify({ voicawTheme: 1, name, base, colors: baseColours(base) }, null, 2)}\n`;
}

export function colourTables() {
  const dark = baseColours('dark');
  const light = baseColours('light');
  const swatch = (hex) => `<span class="swatch" style="--swatch:${hex}"></span><code>${hex}</code>`;
  return GROUPS.map(([title, note, colours]) => `<h3>${title}</h3>
    ${note ? `<p>${note}</p>\n    ` : ''}<div class="table"><table class="colours">
      <tr><th>Name</th><th>What it colours</th><th>Dark</th><th>Light</th></tr>
      ${Object.entries(colours).map(([name, text]) => `<tr><td><code>${name}</code></td><td>${text}${SEE_THROUGH.includes(name) ? ' <em>Can be see-through.</em>' : ''}</td><td>${swatch(dark[name])}</td><td>${swatch(light[name])}</td></tr>`).join('\n      ')}
    </table></div>`).join('\n    ');
}
