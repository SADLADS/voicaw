import React from 'react';
import { Trans } from 'react-i18next';
import { faClock } from '@fortawesome/free-solid-svg-icons';
import Avatar from './Avatar';
import { Icon } from './Icon';
import ChannelIcon from './guild/ChannelIcon';
import { useTimestampText } from '../utils/timestamps';
import { useDateFormat } from '../utils/dateFormat';
import { t } from '../i18n';

// One "@time" format: the time as it will read (a relative one counting), and the format's name.
function TimestampChoice({ unix, style }) {
  const preview = useTimestampText(unix, style);
  return (
    <>
      <Icon icon={faClock} className="mention-suggestion-at" fixedWidth />
      <span>{preview}</span>
      <span className="mention-suggestion-note">{t(`chat.timestampDialog.styles.${style}`)}</span>
    </>
  );
}

// The "@name" autocomplete list shown above the composer, like EmojiSuggestions (and styled
// the same): `items` from searchMentions (utils/mentions): people, roles (in their colour),
// @everyone and @here (and "@time" at the end for "@t" to "@tim"). With `symbol` "#", the
// "#channel" list (items from searchChannels). With `time`, "@time": a timestamp in each format
// (`query` the words after it, which no items means aren't a time), then people.
export default function MentionSuggestions({ symbol = '@', time = false, query, items, activeIndex, onPick, onHover }) {
  useDateFormat();
  const channels = symbol === '#';
  let title;
  if (time) {
    title = query.trim()
      ? <Trans i18nKey="chat.suggestions.timeFor" values={{ query: query.trim() }} components={{ b: <strong /> }} />
      : t('chat.suggestions.time');
  } else if (query) {
    title = <Trans i18nKey="chat.suggestions.matching" values={{ query: `${symbol}${query}` }} components={{ b: <strong /> }} />;
  } else {
    title = channels ? t('chat.suggestions.channels') : t('common.members');
  }
  return (
    <div className="emoji-suggestions mention-suggestions" role="listbox" aria-label={time ? t('chat.suggestions.time') : channels ? t('chat.suggestions.channels') : t('chat.suggestions.mentions')}>
      <div className="emoji-suggestions-title">{title}</div>
      {time && items.length === 0 && <div className="mention-suggestions-hint">{t('chat.suggestions.timeHint')}</div>}
      {items.map((item, i) => (
        <React.Fragment key={`${item.kind}-${item.id ?? item.style ?? item.name}`}>
        {time && item.kind === 'user' && items[i - 1]?.kind !== 'user' && (
          <div className="emoji-suggestions-title mention-suggestions-section">{t('common.members')}</div>
        )}
        <div
          role="option"
          aria-selected={i === activeIndex}
          className={`emoji-suggestion mention-suggestion-${item.kind}${i === activeIndex ? ' active' : ''}`}
          // mousedown (not click) so the message box keeps focus.
          onMouseDown={(e) => {
            e.preventDefault();
            onPick(item);
          }}
          onMouseEnter={() => onHover(i)}
        >
          {item.kind === 'user' ? (
            <>
              <Avatar userId={item.id} className="mention-suggestion-avatar" />
              <span>{item.name}</span>
              {item.username && item.username !== item.name && <span className="mention-suggestion-note">{item.username}</span>}
            </>
          ) : item.kind === 'timestamp' ? (
            <TimestampChoice unix={item.unix} style={item.style} />
          ) : item.kind === 'timeShortcut' ? (
            <>
              <Icon icon={faClock} className="mention-suggestion-at" fixedWidth />
              <span>{`@${item.name}`}</span>
              <span className="mention-suggestion-note">{t('chat.suggestions.timeShortcut')}</span>
            </>
          ) : item.kind === 'channel' ? (
            <>
              <ChannelIcon channel={item} className="mention-suggestion-at" />
              <span>{item.name}</span>
              {item.category && <span className="mention-suggestion-note">{item.category}</span>}
            </>
          ) : (
            <>
              <span className="mention-suggestion-at" style={item.color ? { color: item.color } : undefined}>@</span>
              <span style={item.color ? { color: item.color } : undefined}>{item.kind === 'everyone' ? `@${item.name}` : item.name}</span>
              {item.description && <span className="mention-suggestion-note">{item.description}</span>}
            </>
          )}
        </div>
        </React.Fragment>
      ))}
    </div>
  );
}
