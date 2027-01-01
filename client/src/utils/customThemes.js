import { t } from '../i18n';

// Themes made by people: JSON files imported in Settings → Appearance (Custom themes in
// docs/client.md). A file is
//   { "voicawTheme": 1, "name": "Ocean", "base": "dark", "colors": { "accent": "#2277cc" } }
// `base` ('dark' or 'light') is the built-in theme underneath: it gives the colours the file
// leaves out, the browser's own controls and code highlighting. `colors` are voicaw.css's colour
// tokens without their `--vc-`.
//
// Kept on this device only (localStorage `customThemes`, a list of { id, name, base, colors });
// utils/theme.js puts the chosen one on the page (`theme` is then `custom:<id>`), and index.html
// does before the CSS loads.
//
// Files come from other people, so colours are hex and nothing else: a token is used as it is in
// the CSS, where `url(...)` would load another site's picture (and tell it who's looking).

export const MAX_THEMES = 20;
export const MAX_NAME = 32;
const MAX_FILE_BYTES = 64 * 1024;
const STORAGE_KEY = 'customThemes';
const CHOICE = 'custom:';

// Every colour a theme sets (customThemes.test.js checks it against voicaw.css), but --vc-logo:
// the bird never changes colour.
export const COLOURS = [
  'accent', 'accent-hover', 'accent-strong', 'accent-text', 'accent-soft', 'on-accent',
  'action', 'action-hover', 'action-text', 'action-soft', 'on-action',
  'bg-rail', 'bg-base', 'bg-subtle', 'bg-elevated', 'bg-elevated-hover', 'bg-card', 'bg-hover',
  'border-dark', 'border-light', 'fg', 'fg-muted', 'placeholder',
  'popup', 'spoiler', 'spoiler-hover', 'shadow', 'popup-shadow',
  'online', 'success', 'success-hover', 'idle', 'warning', 'warning-hover', 'on-warning',
  'danger', 'danger-hover', 'danger-text', 'danger-soft', 'warning-soft',
  'link', 'unread', 'mention-badge', 'on-mention-badge',
  'collab-1', 'collab-2', 'collab-3', 'collab-4', 'collab-5', 'collab-6',
];
// Tints and shadows may be see-through. Anything else would show what's behind it (and
// Android's system bars take only solid colours).
const SEE_THROUGH = new Set(['accent-soft', 'action-soft', 'danger-soft', 'warning-soft', 'shadow', 'popup-shadow']);

// Text and what it's read on, and the contrast to warn under: WCAG's 4.5:1 for text.
const READABLE = [
  ['fg', 'bg-subtle'], ['fg', 'bg-base'], ['fg', 'bg-elevated'], ['fg', 'popup'],
  ['fg-muted', 'bg-subtle'], ['fg-muted', 'bg-base'],
  ['link', 'bg-subtle'], ['accent-text', 'bg-subtle'], ['danger-text', 'bg-subtle'],
  ['on-accent', 'accent'], ['on-mention-badge', 'mention-badge'],
];
const MIN_CONTRAST = 4.5;

// '#RGB', '#RGBA', '#RRGGBB' or '#RRGGBBAA' -> '#rrggbb' or '#rrggbbaa'; anything else null.
export function parseHex(value) {
  if (typeof value !== 'string' || !/^#(?:[0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.test(value)) return null;
  const digits = value.slice(1).toLowerCase();
  const full = digits.length <= 4 ? [...digits].map((d) => d + d).join('') : digits;
  return `#${full.length === 8 && full.endsWith('ff') ? full.slice(0, 6) : full}`;
}

function parseColour(name, value) {
  const hex = parseHex(value);
  return hex && (hex.length === 7 || SEE_THROUGH.has(name)) ? hex : null;
}

// voicaw.css writes see-through colours as rgba(): those become hex in an exported file.
export function toHex(value) {
  const text = value.trim();
  const rgba = /^rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*(?:,\s*([\d.]+)\s*)?\)$/.exec(text);
  if (!rgba) return parseHex(text);
  const parts = [rgba[1], rgba[2], rgba[3], Math.round(Number(rgba[4] ?? 1) * 255)];
  return parseHex(`#${parts.map((n) => Number(n).toString(16).padStart(2, '0')).join('')}`);
}

function luminance(hex) {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function contrast(a, b) {
  const [light, dark] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (light + 0.05) / (dark + 0.05);
}

// A built-in theme's colours, read from voicaw.css itself (its preview selector), as hex.
export function builtInColours(theme) {
  const probe = document.createElement('span');
  probe.dataset.themePreview = theme;
  probe.hidden = true;
  document.body.appendChild(probe);
  const style = getComputedStyle(probe);
  const colours = {};
  for (const name of COLOURS) {
    const hex = toHex(style.getPropertyValue(`--vc-${name}`));
    if (hex) colours[name] = hex;
  }
  probe.remove();
  return colours;
}

const isObject = (value) => Boolean(value) && typeof value === 'object' && !Array.isArray(value);

function cleanName(name) {
  // Control and direction characters could garble the Settings page around the name.
  return typeof name === 'string' ? name.replace(/[\p{Cc}\p{Cf}]/gu, '').replace(/\s+/g, ' ').trim() : '';
}

// A theme file's text -> { theme: { name, base, colors }, unknown: [names not used],
// unreadable: [[text, background]] }. Throws an Error in words when it can't be used.
export function parseThemeFile(text) {
  let file;
  try {
    file = JSON.parse(text);
  } catch {
    throw new Error(t('settings.theme.custom.errors.notJson'));
  }
  if (!isObject(file) || !Object.hasOwn(file, 'voicawTheme')) throw new Error(t('settings.theme.custom.errors.notTheme'));
  if (file.voicawTheme !== 1) throw new Error(t('settings.theme.custom.errors.version'));
  const name = cleanName(file.name);
  if (!name || name.length > MAX_NAME) throw new Error(t('settings.theme.custom.errors.name', { max: MAX_NAME }));
  if (file.base !== 'dark' && file.base !== 'light') throw new Error(t('settings.theme.custom.errors.base'));
  if (!isObject(file.colors)) throw new Error(t('settings.theme.custom.errors.noColours'));

  const colors = {};
  const unknown = [];
  for (const [key, value] of Object.entries(file.colors)) {
    if (!COLOURS.includes(key)) {
      unknown.push(key.slice(0, 40));
      continue;
    }
    const colour = parseColour(key, value);
    if (!colour) {
      const solid = parseHex(value) !== null;
      throw new Error(t(`settings.theme.custom.errors.${solid ? 'seeThrough' : 'colour'}`, { name: key }));
    }
    colors[key] = colour;
  }
  if (!Object.keys(colors).length) throw new Error(t('settings.theme.custom.errors.noColours'));

  const all = { ...builtInColours(file.base), ...colors };
  const unreadable = READABLE.filter(([fg, bg]) => (colors[fg] || colors[bg]) && all[fg] && all[bg]
    && contrast(all[fg], all[bg]) < MIN_CONTRAST);
  return { theme: { name, base: file.base, colors }, unknown, unreadable };
}

export async function readThemeFile(file) {
  if (file.size > MAX_FILE_BYTES) throw new Error(t('settings.theme.custom.errors.tooBig'));
  return parseThemeFile(await file.text());
}

// The same file back: what's imported can be exported, changed and imported again.
export function themeFileText({ name, base, colors }) {
  return `${JSON.stringify({ voicawTheme: 1, name, base, colors }, null, 2)}\n`;
}

export function themeFileName(name) {
  const slug = name.toLowerCase().replace(/[^\p{L}\p{M}\p{N}]+/gu, '-').replace(/^-+|-+$/g, '');
  return `${slug || 'theme'}.voicaw-theme.json`;
}

// What's stored, checked again: only whole themes with known, valid colours come out.
export function loadCustomThemes() {
  try {
    const saved = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? '[]');
    if (!Array.isArray(saved)) return [];
    return saved
      .filter((theme) => isObject(theme) && typeof theme.id === 'string' && typeof theme.name === 'string'
        && (theme.base === 'dark' || theme.base === 'light') && isObject(theme.colors))
      .map(({ id, name, base, colors }) => ({
        id, name, base, colors: Object.fromEntries(Object.entries(colors).filter(([key, value]) => COLOURS.includes(key) && parseColour(key, value))),
      }));
  } catch {
    return [];
  }
}

// Throws in words when this device won't keep them.
export function saveCustomThemes(themes) {
  try {
    if (themes.length) localStorage.setItem(STORAGE_KEY, JSON.stringify(themes));
    else localStorage.removeItem(STORAGE_KEY);
  } catch {
    throw new Error(t('settings.theme.custom.errors.storage'));
  }
}

export const customChoice = (id) => `${CHOICE}${id}`;

// The custom theme a stored choice names, or undefined.
export function findCustom(themes, choice) {
  return typeof choice === 'string' && choice.startsWith(CHOICE)
    ? themes.find((theme) => theme.id === choice.slice(CHOICE.length))
    : undefined;
}

// Its colours as CSS properties ({ '--vc-accent': '#2277cc' }), for an element's style.
export function colourProperties(theme) {
  return Object.fromEntries(Object.entries(theme.colors).map(([name, value]) => [`--vc-${name}`, value]));
}
