// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import { EXAMPLE_THEME, renderThemeGuide } from '../../../website/build.mjs';
import { COLOUR_NAMES, SEE_THROUGH, baseColours, starterFile } from '../../../website/theme-colours.mjs';
import { COLOURS, parseThemeFile } from './customThemes';

// The theme guide (voicaw.com/themes/, website/) against what the app takes.
describe('the theme guide', () => {
  it('describes every colour the app takes, and no others', () => {
    expect([...COLOUR_NAMES].sort()).toEqual([...COLOURS].sort());
  });

  it('says which can be see-through', () => {
    const takes = (name) => {
      try {
        return Boolean(parseThemeFile(JSON.stringify({ voicawTheme: 1, name: 'x', base: 'dark', colors: { [name]: '#11223344' } })));
      } catch {
        return false;
      }
    };
    expect(COLOURS.filter(takes).sort()).toEqual([...SEE_THROUGH].sort());
  });

  it.each(['dark', 'light'])('has a %s starter file that imports whole and reads well', (base) => {
    const { theme, unknown, unreadable } = parseThemeFile(starterFile(base));
    expect(theme).toMatchObject({ base, colors: baseColours(base) });
    expect([unknown, unreadable]).toEqual([[], []]);
  });

  it('has an example that imports as written', () => {
    expect(parseThemeFile(JSON.stringify(EXAMPLE_THEME)).theme.colors).toEqual(EXAMPLE_THEME.colors);
  });

  it('is built with its tables and files', () => {
    const pages = renderThemeGuide({ APP_URL: 'https://app.example', STYLE_VERSION: '1' });
    expect(pages.map((page) => page.file)).toEqual(['themes/dark.voicaw-theme.json', 'themes/light.voicaw-theme.json', 'themes/index.html']);
    const { html } = pages[2];
    expect(html).not.toContain('{{');
    for (const name of COLOURS) expect(html).toContain(`<td><code>${name}</code></td>`);
  });
});
