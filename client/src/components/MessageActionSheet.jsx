import React, { useEffect, useRef, useState } from 'react';
import { Icon } from './Icon';
import { faComments, faCopy, faEdit, faLinkSlash, faReply, faRobot, faShare, faThumbtack, faTrash, faFlag, faClockRotateLeft, faUserGroup, faUserSlash } from '@fortawesome/free-solid-svg-icons';
import { useEmojiIndex } from '../emoji/emojiContext';
import { useCustomEmoji } from '../emoji/customEmojiContext';
import { quickReactions } from '../emoji/quickReactions';
import { groupReactions } from '../utils/reactions';
import { displayName } from '../utils/profiles';
import { useBackClosesWhile } from '../hooks/useBackCloses';
import { t } from '../i18n';

// Mobile: what a long press on a message opens (in place of the desktop hover menu). A row of
// quick reactions (plus the full picker), then View reactions (`onViewReactions`, once it has
// some, as the desktop menu) / Reply / Forward (`onForward`) / Edit / Pin (or Unpin) / Create thread / Copy text /
// Edit history (`onShowEdits`, for an edited message) / Remove previews (`onRemovePreviews`, when you may) / Delete. Actions the
// message doesn't allow are left out: nothing but copying for one still sending or failed,
// and editing only your own (deleting: your own, or `canDelete`, e.g. a guild's owner; pinning:
// `onTogglePin`, when you may).
// `apps` (a guild channel's bots' message commands) are listed under Apps; `onRunApp(command)`.
// `onClose` also runs after any action. Back closes it.
export default function MessageActionSheet({
  msg,
  isOwn,
  canDelete = isOwn,
  canReact = true,
  myReactions,
  onReact,
  onMoreReactions,
  onViewReactions,
  onReply,
  onForward,
  onEdit,
  onTogglePin,
  onCreateThread,
  onCopy,
  onShowEdits,
  onRemovePreviews,
  onDelete,
  onReport,
  // Your own imported message (history imports): "This wasn't me" unlinks you from its archive author.
  onNotMe,
  apps = [],
  onRunApp,
  onClose,
}) {
  const index = useEmojiIndex();
  const custom = useCustomEmoji();
  const [confirmingDelete, setConfirmingDelete] = useState(false);
  // Lifting the finger that long-pressed the message fires a click where it is, which is now
  // on this sheet (or its backdrop). Only clicks from a touch that started here count.
  const touchedHere = useRef(false);
  const sent = msg.status !== 'pending' && msg.status !== 'failed';

  useBackClosesWhile(true, onClose, 'voicawMenu');

  useEffect(() => {
    const onKey = (e) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [onClose]);

  const act = (action) => () => {
    action();
    onClose();
  };

  return (
    <div
      className="action-sheet-backdrop"
      onPointerDown={() => { touchedHere.current = true; }}
      onClickCapture={(e) => {
        if (!touchedHere.current) {
          e.preventDefault();
          e.stopPropagation();
        }
      }}
      onClick={onClose}
    >
      <div
        className="action-sheet"
        role="dialog"
        aria-label={t('chat.messageMenu.label')}
        onClick={(e) => e.stopPropagation()}
      >
        {sent && canReact && index && !confirmingDelete && (
          <div className="action-sheet-reactions" role="group" aria-label={t('chat.messageMenu.react')}>
            {quickReactions(index, 6, custom).map(({ id, text, name, alt, src }) => (
              <button
                key={id}
                type="button"
                className={`action-sheet-reaction${myReactions.has(text) ? ' mine' : ''}`}
                aria-label={t('chat.messageMenu.reactWith', { name })}
                aria-pressed={myReactions.has(text)}
                onClick={act(() => onReact(text))}
              >
                <img className="emoji" src={src} alt={alt} draggable={false} />
              </button>
            ))}
            <button
              type="button"
              className="action-sheet-reaction action-sheet-more"
              aria-label={t('chat.messageMenu.moreReactions')}
              onClick={() => { onClose(); onMoreReactions(); }}
            >
              +
            </button>
          </div>
        )}

        {confirmingDelete ? (
          <div className="action-sheet-confirm">
            <p>{t('chat.messageMenu.confirmDelete')}</p>
            <button type="button" className="action-sheet-item danger" onClick={act(onDelete)}>
              <Icon icon={faTrash} /> {t('common.delete')}
            </button>
            <button type="button" className="action-sheet-item" onClick={() => setConfirmingDelete(false)}>
              {t('common.cancel')}
            </button>
          </div>
        ) : (
          <div className="action-sheet-items">
            {sent && onViewReactions && groupReactions(msg.reactions).length > 0 && (
              <button type="button" className="action-sheet-item" onClick={act(onViewReactions)}>
                <Icon icon={faUserGroup} /> {t('chat.messageMenu.viewReactionsSheet')}
              </button>
            )}
            {sent && onReply && (
              <button type="button" className="action-sheet-item" onClick={act(onReply)}>
                <Icon icon={faReply} /> {t('common.reply')}
              </button>
            )}
            {sent && onForward && (
              <button type="button" className="action-sheet-item" onClick={act(onForward)}>
                <Icon icon={faShare} /> {t('chat.messageMenu.forwardSheet')}
              </button>
            )}
            {sent && isOwn && onEdit && (
              <button type="button" className="action-sheet-item" onClick={act(onEdit)}>
                <Icon icon={faEdit} /> {t('common.edit')}
              </button>
            )}
            {sent && onTogglePin && (
              <button type="button" className="action-sheet-item" onClick={act(onTogglePin)}>
                <Icon icon={faThumbtack} /> {msg.pinned_at ? t('chat.messageMenu.unpinSheet') : t('chat.messageMenu.pinSheet')}
              </button>
            )}
            {sent && onCreateThread && (
              <button type="button" className="action-sheet-item" onClick={act(onCreateThread)}>
                <Icon icon={faComments} /> {t('chat.messageMenu.createThreadSheet')}
              </button>
            )}
            {msg.plaintext && (
              <button type="button" className="action-sheet-item" onClick={act(onCopy)}>
                <Icon icon={faCopy} /> {t('chat.messageMenu.copyTextSheet')}
              </button>
            )}
            {onShowEdits && (
              <button type="button" className="action-sheet-item" onClick={act(onShowEdits)}>
                <Icon icon={faClockRotateLeft} /> {t('chat.messageMenu.editHistory')}
              </button>
            )}
            {sent && onRemovePreviews && (
              <button type="button" className="action-sheet-item" onClick={act(onRemovePreviews)}>
                <Icon icon={faLinkSlash} /> {t('chat.messageMenu.removePreviewsSheet')}
              </button>
            )}
            {sent && apps.length > 0 && (
              <div className="action-sheet-apps" role="group" aria-label={t('commands.apps.label')}>
                <div className="action-sheet-heading">{t('commands.apps.label')}</div>
                {apps.map((command) => (
                  <button key={command.id} type="button" className="action-sheet-item" onClick={act(() => onRunApp(command))}>
                    <Icon icon={faRobot} /> {command.name}
                    <span className="action-sheet-hint">{displayName(command.bot?.id, command.bot?.name)}</span>
                  </button>
                ))}
              </div>
            )}
            {sent && onNotMe && (
              <button type="button" className="action-sheet-item" onClick={act(onNotMe)}>
                <Icon icon={faUserSlash} /> {t('chat.imported.notMe')}
              </button>
            )}
            {sent && !isOwn && onReport && (
              <button type="button" className="action-sheet-item danger" onClick={act(onReport)}>
                <Icon icon={faFlag} /> {t('chat.report.menuMessage')}
              </button>
            )}
            {sent && canDelete && (
              <button type="button" className="action-sheet-item danger" onClick={() => setConfirmingDelete(true)}>
                <Icon icon={faTrash} /> {t('common.delete')}
              </button>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
