import React from 'react';
import { setMessageDoubleClick, useMessageDoubleClick } from '../utils/messageDoubleClick';
import StatusEmojiButton from './StatusEmojiButton';
import { t } from '../i18n';

const CHOICES = [
  ['none', 'settings.messageDoubleClick.none', 'settings.messageDoubleClick.noneHint'],
  ['reply', 'settings.messageDoubleClick.reply', 'settings.messageDoubleClick.replyHint'],
  ['react', 'settings.messageDoubleClick.react', 'settings.messageDoubleClick.reactHint'],
];

// Settings → Appearance: what double-clicking (or double-tapping) a message does, on this
// device only (utils/messageDoubleClick.js): nothing, reply, or react with the emoji picked here.
export default function MessageDoubleClickSettings() {
  const { action, emoji } = useMessageDoubleClick();
  return (
    <div className="settings-card">
      <h5>{t('settings.messageDoubleClick.title')}</h5>
      <div role="radiogroup" aria-label={t('settings.messageDoubleClick.title')}>
        {CHOICES.map(([value, label, hint]) => (
          <label key={value} className="settings-toggle message-display-choice">
            <input
              type="radio" name="message-double-click" value={value}
              checked={action === value}
              onChange={() => setMessageDoubleClick({ action: value })}
            />
            {' '}<span>{t(label)}<span className="vc-hint">{t(hint)}</span></span>
          </label>
        ))}
      </div>
      {/* Outside the labels: a click in the picker mustn't count as one on a radio. */}
      <div className="double-click-emoji">
        <span>{t('settings.messageDoubleClick.emoji')}</span>
        <StatusEmojiButton
          emoji={emoji}
          removable={false}
          // Picking an emoji means reacting with it.
          onChange={(picked) => { if (picked) setMessageDoubleClick({ action: 'react', emoji: picked }); }}
        />
      </div>
      <p className="vc-hint">{t('settings.messageDoubleClick.hint')}</p>
    </div>
  );
}
