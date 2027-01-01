// @vitest-environment jsdom
import { readFileSync } from 'node:fs';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  COLOURS, MAX_THEMES, contrast, loadCustomThemes, parseHex, parseThemeFile, readThemeFile, themeFileName, themeFileText, toHex,
} from './customThemes';

const file = (changes = {}) => JSON.stringify({
  voicawTheme: 1, name: 'Ocean', base: 'dark', colors: { accent: '#2277CC' }, ...changes,
});

beforeEach(() => localStorage.clear());

describe('theme files', () => {
  it("know every colour token but the logo's", () => {
    const css = readFileSync('src/assets/css/voicaw.css', 'utf8');
    const light = css.slice(css.indexOf('[data-theme-preview="light"] {'));
    const tokens = [...light.slice(0, light.indexOf('\n}')).matchAll(/--vc-([a-z0-9-]+)\s*:/g)].map((m) => m[1]);
    expect([...COLOURS].sort()).toEqual(tokens.filter((name) => name !== 'logo').sort());
  });

  it('are read, with colours written one way', () => {
    expect(parseThemeFile(file({ name: '  Deep\n Ocean ', colors: { accent: '#27C', shadow: '#00000040' } })).theme)
      .toEqual({ name: 'Deep Ocean', base: 'dark', colors: { accent: '#2277cc', shadow: '#00000040' } });
  });

  it('come back the same when exported', () => {
    const { theme } = parseThemeFile(file());
    expect(parseThemeFile(themeFileText(theme)).theme).toEqual(theme);
  });

  it.each([
    ['not JSON', '{', /valid JSON/],
    ['another file', '{"name":"x"}', /isn’t a Voicaw theme/],
    ['a list', '[]', /isn’t a Voicaw theme/],
    ['a later version', file({ voicawTheme: 2 }), /different version/],
    ['no name', file({ name: ' ' }), /name/],
    ['a long name', file({ name: 'x'.repeat(33) }), /32/],
    ['another base', file({ base: 'slack' }), /base/],
    ['no colours', file({ colors: {} }), /colors/],
    ['a see-through background', file({ colors: { 'bg-base': '#00000080' } }), /see-through/],
  ])('are refused: %s', (_, text, message) => {
    expect(() => parseThemeFile(text)).toThrow(message);
  });

  it.each(['url(https://example.com/x.png)', 'red', 'var(--vc-fg)', '#12345', '#fff; color: red', 5, null, ['#fff']])(
    'take only hex colours, not %s',
    (value) => expect(() => parseThemeFile(file({ colors: { 'bg-base': value } }))).toThrow(/hex colour/),
  );

  it("list names that aren't colours, the logo's among them", () => {
    const { theme, unknown } = parseThemeFile(file({ colors: { accent: '#2277cc', acent: 'x', logo: '#ffffff' } }));
    expect(unknown).toEqual(['acent', 'logo']);
    expect(theme.colors).toEqual({ accent: '#2277cc' });
  });

  it('say which text is hard to read', () => {
    expect(parseThemeFile(file({ colors: { fg: '#222222', 'bg-subtle': '#111111' } })).unreadable).toContainEqual(['fg', 'bg-subtle']);
    expect(parseThemeFile(file({ colors: { fg: '#ffffff', 'bg-subtle': '#111111' } })).unreadable).not.toContainEqual(['fg', 'bg-subtle']);
  });

  it("aren't read when far too big", async () => {
    const text = vi.fn();
    await expect(readThemeFile({ size: 10_000_000, text })).rejects.toThrow(/too big/);
    expect(text).not.toHaveBeenCalled();
  });

  it('are named after the theme', () => {
    expect(themeFileName('Ol’ Ocean!')).toBe('ol-ocean.voicaw-theme.json');
    expect(themeFileName('海')).toBe('海.voicaw-theme.json');
    expect(themeFileName('../')).toBe('theme.voicaw-theme.json');
  });
});

describe('colours', () => {
  it('are turned into hex', () => {
    expect(parseHex('#ABCDEFFF')).toBe('#abcdef');
    expect(toHex(' rgba(106, 82, 201, 0.18)')).toBe('#6a52c92e');
    expect(toHex('rgb(1, 2, 3)')).toBe('#010203');
    expect(toHex('')).toBeNull();
  });

  it('have a contrast', () => {
    expect(contrast('#000000', '#ffffff')).toBeCloseTo(21);
    expect(contrast('#777777', '#777777')).toBe(1);
  });
});

it('checks what was stored again', () => {
  localStorage.setItem('customThemes', JSON.stringify([
    { id: 'a', name: 'A', base: 'dark', colors: { accent: '#112233', 'bg-base': 'url(x)', nope: '#112233' } },
    { id: 'b', name: 'B', base: 'slack', colors: {} }, null,
  ]));
  expect(loadCustomThemes()).toEqual([{ id: 'a', name: 'A', base: 'dark', colors: { accent: '#112233' } }]);
  localStorage.setItem('customThemes', 'broken');
  expect(loadCustomThemes()).toEqual([]);
  expect(MAX_THEMES).toBe(20);
});
