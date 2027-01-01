import React, { useRef, useState } from 'react';
import { InlineError } from './ErrorState';
import { addCustomTheme, BASES, deleteCustomTheme, setSeasonalThemes, setThemeChoice, useTheme } from '../utils/theme';
import {
  builtInColours, colourProperties, customChoice, findCustom, readThemeFile, themeFileName, themeFileText,
} from '../utils/customThemes';
import { isAndroidApp } from '../utils/android';
import { triggerDownload } from '../utils/saveFile';
import { t } from '../i18n';

const OPTIONS = [
  { value: 'dark', labelKey: 'settings.theme.dark' },
  { value: 'light', labelKey: 'settings.theme.light' },
  { value: 'familiar', labelKey: 'settings.theme.familiar' },
  { value: 'halloween', labelKey: 'settings.theme.halloween' },
  { value: 'christmas', labelKey: 'settings.theme.christmas' },
  { value: 'slack', labelKey: 'settings.theme.slack' },
  { value: 'galaxy', labelKey: 'settings.theme.galaxy' },
  { value: 'system', labelKey: 'settings.theme.system' },
];

// A little picture of a theme in its own colours: data-theme-preview gives it that theme's
// tokens (voicaw.css), so it's drawn from the real values. The rail with the logo, the
// sidebar with the open row, the chat with two lines and the message box with Send. A custom
// theme's picture is its base's with its colours over it (`style`), as on the page.
function ThemeScene({ theme, style }) {
  return (
    <span className="theme-preview" data-theme-preview={theme} style={style}>
      <span className="theme-preview-rail">
        <span className="theme-preview-logo" />
        <span className="theme-preview-icon" />
        <span className="theme-preview-icon" />
      </span>
      <span className="theme-preview-side">
        <span className="theme-preview-row active" />
        <span className="theme-preview-row" />
        <span className="theme-preview-row short" />
      </span>
      <span className="theme-preview-chat">
        <span className="theme-preview-line" />
        <span className="theme-preview-line short" />
        <span className="theme-preview-box" />
      </span>
    </span>
  );
}

// Match system: Dark and Light, split corner to corner.
function ThemePreview({ value, custom }) {
  if (custom) return <ThemeScene theme={custom.base} style={colourProperties(custom)} />;
  if (value !== 'system') return <ThemeScene theme={value} />;
  return (
    <span className="theme-preview-system">
      <ThemeScene theme="dark" />
      <ThemeScene theme="light" />
    </span>
  );
}

// Import, export and delete (utils/customThemes). Export saves the chosen theme, a built-in one
// too: a file with every colour in it to start from.
function CustomThemeActions() {
  const { choice, custom, theme } = useTheme();
  const fileRef = useRef(null);
  // { error } or { name, inUse, unknown, unreadable } (what the last import had to say)
  const [result, setResult] = useState(null);
  const chosen = findCustom(custom, choice);

  const pick = async (e) => {
    const file = e.target.files?.[0];
    e.target.value = ''; // so the same file, changed, can be picked again
    if (!file) return;
    setResult(null);
    try {
      const { theme: imported, unknown, unreadable } = await readThemeFile(file);
      const { name } = imported;
      if (custom.some((other) => other.name === name) && !window.confirm(t('settings.theme.custom.confirmReplace', { name }))) return;
      const inUse = addCustomTheme(imported) === choice;
      setResult({ name, inUse, unknown, unreadable });
    } catch (error) {
      setResult({ error });
    }
  };

  const exportTheme = async () => {
    const source = chosen ?? { name: t(`settings.theme.${theme}`), base: BASES[theme], colors: builtInColours(theme) };
    const url = URL.createObjectURL(new Blob([themeFileText(source)], { type: 'application/json' }));
    await triggerDownload(url, themeFileName(source.name));
    setTimeout(() => URL.revokeObjectURL(url), 60_000);
  };

  const remove = () => {
    if (!window.confirm(t('settings.theme.custom.confirmDelete', { name: chosen.name }))) return;
    setResult(null);
    try {
      deleteCustomTheme(chosen.id);
    } catch (error) {
      setResult({ error });
    }
  };

  return (
    <>
      <div className="theme-actions">
        <button type="button" className="btn btn-sm btn-secondary" onClick={() => fileRef.current.click()}>
          {t('settings.theme.custom.import')}
        </button>
        <button type="button" className="btn btn-sm btn-secondary" onClick={exportTheme}>
          {t('settings.theme.custom.export')}
        </button>
        {chosen && (
          <button type="button" className="btn btn-sm btn-danger" onClick={remove}>
            {t('settings.theme.custom.delete')}
          </button>
        )}
        {/* Android's file picker greys out .json files its apps saved as another type. */}
        <input
          ref={fileRef}
          type="file"
          accept={isAndroidApp() ? undefined : '.json,application/json'}
          hidden
          onChange={pick}
          aria-label={t('settings.theme.custom.file')}
        />
      </div>
      <p className="vc-hint">
        {t('settings.theme.custom.hint')}{' '}
        <a href="https://voicaw.com/themes/" target="_blank" rel="noreferrer">{t('settings.theme.custom.guide')}</a>
      </p>
      {/* In the base theme's own colours (data-theme-preview), so they can be read even when the
          custom theme they're about can't. */}
      {result?.error && (
        <div data-theme-preview={theme}>
          <InlineError title={t('settings.theme.custom.failed')} error={result.error} />
        </div>
      )}
      {result?.name && (
        <div className="theme-import-result" role="status" data-theme-preview={theme}>
          <p>{t(`settings.theme.custom.${result.inUse ? 'updated' : 'added'}`, { name: result.name })}</p>
          {result.unreadable.length > 0 && (
            <p>{t('settings.theme.custom.unreadable', { pairs: result.unreadable.map((pair) => pair.join(' / ')).join(', ') })}</p>
          )}
          {result.unknown.length > 0 && (
            <p>{t('settings.theme.custom.unknown', { names: result.unknown.slice(0, 10).join(', ') })}</p>
          )}
        </div>
      )}
    </>
  );
}

// Settings → Appearance: the theme, on this device only (utils/theme).
export default function ThemeSettings() {
  const { choice, custom, theme } = useTheme();
  const options = [
    ...OPTIONS.map(({ value, labelKey }) => ({ value, label: t(labelKey) })),
    ...custom.map((item) => ({ value: customChoice(item.id), label: item.name, custom: item })),
  ];

  // Arrow keys move between the options, like radio buttons.
  const onKeyDown = (e) => {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    if (!step) return;
    e.preventDefault();
    const index = options.findIndex((o) => o.value === choice);
    const next = options[(index + step + options.length) % options.length];
    setThemeChoice(next.value);
    e.currentTarget.querySelector(`[data-value="${next.value}"]`)?.focus();
  };

  return (
    <div className="settings-card">
      <h5>{t('settings.theme.title')}</h5>
      <div className="theme-options" role="radiogroup" aria-label={t('settings.theme.title')} onKeyDown={onKeyDown}>
        {options.map((option) => (
          <button
            key={option.value}
            type="button"
            role="radio"
            aria-checked={choice === option.value}
            tabIndex={choice === option.value ? 0 : -1}
            data-value={option.value}
            className={`theme-option${choice === option.value ? ' selected' : ''}`}
            onClick={() => setThemeChoice(option.value)}
          >
            <span className="theme-preview-frame" aria-hidden="true">
              <ThemePreview value={option.value} custom={option.custom} />
            </span>
            <span className="theme-option-name">{option.label}</span>
          </button>
        ))}
      </div>
      <p className="vc-hint">
        {choice !== 'system' && t('settings.theme.hint')}
        {choice === 'system' && (theme === 'light' ? t('settings.theme.hintSystemLight') : t('settings.theme.hintSystemDark'))}
      </p>
      <CustomThemeActions />
    </div>
  );
}

// Settings → Appearance: Halloween in October and Christmas in December (utils/theme).
export function SeasonalThemeSettings() {
  const { seasonal } = useTheme();
  return (
    <div className="settings-card">
      <h5>{t('settings.seasonalThemes.title')}</h5>
      <label className="settings-toggle">
        <input type="checkbox" checked={seasonal} onChange={(e) => setSeasonalThemes(e.target.checked)} />
        {' '}{t('settings.seasonalThemes.toggle')}
      </label>
      <p className="vc-hint">{t('settings.seasonalThemes.hint')}</p>
    </div>
  );
}
