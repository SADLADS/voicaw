import React, { createContext, memo, useCallback, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import ReactMarkdown, { defaultUrlTransform } from 'react-markdown';
import { useInRouterContext, useNavigate } from 'react-router-dom';
import remarkGfm from 'remark-gfm';
import remarkEmoji from 'remark-emoji';
import { Icon } from './Icon';
import { faEdit, faTrash, faReply, faFaceSmile, faShare, faSquarePollHorizontal, faThumbtack, faTriangleExclamation } from '@fortawesome/free-solid-svg-icons';
import Attachment from './Attachment';
import MessageReactions from './MessageReactions';
import UrlPreviews from './UrlPreviews';
import { drawnByApp, isGifLinkOnly, SUPPRESS_EMBEDS } from '../utils/linkPreviews';
import { usePrivacyPrefs } from '../utils/privacy';
import MessageEmbeds from './MessageEmbeds';
import MessageFiles from './MessageFiles';
import MessageComponents from './MessageComponents';
import { EphemeralFooter, InteractionHeader, ThinkingLine } from './InteractionNotes';
import { isEphemeral, isThinking } from '../utils/botComponents';
import Poll from './Poll';
import PollEndNotice from './PollEndNotice';
import PinNotice from './PinNotice';
import CallLogNotice from './CallLogNotice';
import { ThreadStartNotice, ThreadSummary } from './guild/ThreadSummary';
import JoinLogNotice from './guild/JoinLogNotice';
import defaultAvatar from '../assets/images/default.png';
import { useLongPress } from '../hooks/useLongPress';
import { openPersonMenu } from '../utils/personMenu';
import { useSwipeToReply } from '../hooks/useSwipeToReply';
import { useDoubleTap } from '../hooks/useDoubleTap';
import { useMessageDoubleClick } from '../utils/messageDoubleClick';
import InlineMessageEdit from './InlineMessageEdit';
import { isVoiceMessage, placeholderIdFromUrl, summarizeAttachments } from '../utils/attachmentMarkup';
import { useEmojiIndex } from '../emoji/emojiContext';
import { useCustomEmoji } from '../emoji/customEmojiContext';
import { quickReactions } from '../emoji/quickReactions';
import { isEmojiOnly } from '../emoji/emojiIndex';
import { rehypeTwemoji } from '../emoji/rehypeTwemoji';
import { customEmojiToText } from '../emoji/customEmoji';
import { rehypeMentions } from '../utils/rehypeMentions';
import { rehypeTightLists } from '../utils/rehypeTightLists';
import Timestamp from './Timestamp';
import { rehypeHighlightShared } from '../utils/rehypeHighlightShared';
import { isPlainText } from '../utils/plainText';
import { cannotHover, flashRow } from '../utils/flashRow';
import { placeMessageMenu } from '../utils/messageMenuPlacement';
import { hideSpoilers, remarkDiscord, remarkDocument } from '../utils/remarkDiscord';
import { continuesGroup, rowTime, startsNewDay } from '../utils/messageGroups';
import { displayName, useProfiles } from '../utils/profiles';
import ProfilePopover from './ProfilePopover';
import { openUserProfile } from '../utils/userProfile';
import Avatar from './Avatar';
import { formatDateTime, formatLongDate, formatTime, useDateFormat } from '../utils/dateFormat';
import { useMessageDisplay } from '../utils/messageDisplay';
import { parsePoll, pollEnded, pollEndRowPoll } from '../utils/pollMarkup';
import { forwardSource, parseForward } from '../utils/forwardMarkup';
import { hasEditHistory } from '../utils/editHistory';
import { UNKNOWN_CHANNEL, mentionName, mentionsMe as isForMe, mentionsToText, roleName } from '../utils/mentions';
import { ChannelMentionContext } from '../contexts';
import ChannelIcon from './guild/ChannelIcon';
import CodeBlock from './CodeBlock';
import { showContent } from '../utils/mobilePanes';
import { appPathOf, parseChannelLink } from '../utils/guildDisplay';
import { pageMenuTarget } from '../utils/pageMenuTarget';
import { useBlocked, useBlockedWebhookIds } from '../utils/blocks';
import BlockedMessage from './BlockedMessage';
import { ImportedAvatar, ImportedReactions, ImportTag } from './ImportedMessage';
import { t } from '../i18n';

// react-markdown's `components` must keep a stable identity: a new function each render
// is a new component type to React, which remounts (and reloads) every attachment on any
// re-render. The per-message local drafts come in through context instead.
const LocalAttachmentsContext = createContext(null);
// Who mentions are, for one message: { names: { id: username }, roles: { id: { name, color } },
// meId, myRoleIds, everyone (whether it pinged @everyone/@here) }.
const MentionContext = createContext(null);

// A spoiler (`||text||`, from remarkDiscord): hidden until clicked (or Enter), then stays shown.
function Spoiler({ children }) {
  const [revealed, setRevealed] = useState(false);
  if (revealed) return <span className="spoiler revealed">{children}</span>;
  const reveal = (e) => {
    e.stopPropagation();
    setRevealed(true);
  };
  return (
    <span
      className="spoiler"
      role="button"
      tabIndex={0}
      aria-label={t('chat.message.spoiler')}
      onClick={reveal}
      onKeyDown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); reveal(e); } }}
    >
      <span aria-hidden="true">{children}</span>
    </span>
  );
}

// A channel mention (`<#id>`): its icon and current name; clicking opens it. One not known yet
// opens the rest of your guilds (ChannelMentionContext); still unknown (you can't see it, or it's
// gone), it's `#unknown-channel` and does nothing. A pasted channel link (MarkdownLink) passes
// its guild too, and shows `unknown` (the link itself) unless the channel is in that guild.
function ChannelMention({ id, guildId, unknown }) {
  const directory = useContext(ChannelMentionContext);
  const navigate = useNavigate();
  const found = directory?.channels[id];
  const channel = found && (guildId == null || String(found.guildId) === guildId) ? found : null;
  const loadAll = directory?.loadAll;
  useEffect(() => {
    if (!channel) loadAll?.();
  }, [channel, loadAll]);
  if (!channel) {
    return unknown ?? <span className="mention channel-mention unknown"><ChannelIcon className="channel-mention-icon" />{UNKNOWN_CHANNEL}</span>;
  }
  const open = (e) => {
    e.stopPropagation();
    showContent();
    navigate(`/guild/${channel.guildId}/${channel.id}`);
  };
  return (
    <span
      className="mention channel-mention"
      role="link"
      tabIndex={0}
      onClick={open}
      onKeyDown={(e) => { if (e.key === 'Enter') open(e); }}
    >
      <ChannelIcon channel={channel} className="channel-mention-icon" />{channel.name}
    </span>
  );
}

// A mention (from rehypeMentions): `@name`, highlighted more when it's you; a role in its colour;
// @everyone/@here as a mention only if the message pinged them (else plain text); a timestamp
// (Timestamp) in the reader's time.
// Spoilers (remarkDiscord) are drawn by Spoiler. Other spans (code highlighting) only have a class.
function MarkdownSpan({ className, children, ...rest }) {
  const mentions = useContext(MentionContext);
  if (className === 'spoiler') return <Spoiler>{children}</Spoiler>;
  const id = rest['data-mention-id'];
  const roleId = rest['data-role-mention-id'];
  const everyone = rest['data-mention-everyone'];
  const channelId = rest['data-channel-mention-id'];
  if (channelId != null) return <ChannelMention id={channelId} />;
  if (rest['data-timestamp'] != null) return <Timestamp unix={rest['data-timestamp']} style={rest['data-timestamp-style']} />;
  if (id != null) {
    const me = String(mentions?.meId) === id;
    return <span className={`mention${me ? ' mention-me' : ''}`} data-user-id={id}>@{mentionName(mentions?.names, id)}</span>;
  }
  if (roleId != null) {
    const color = mentions?.roles?.[roleId]?.color;
    const mine = (mentions?.myRoleIds ?? []).some((r) => String(r) === roleId);
    return (
      <span className={`mention role-mention${mine ? ' mention-me' : ''}`} style={color ? { '--role-color': color } : undefined}>
        @{roleName(mentions?.roles, roleId)}
      </span>
    );
  }
  if (everyone != null) {
    return mentions?.everyone ? <span className="mention mention-me">@{everyone}</span> : <>@{everyone}</>;
  }
  return <span className={className}>{children}</span>;
}

// A custom emoji; one that's been deleted (image gone) shows as `:name:` text.
function CustomEmojiImage({ src, alt, title }) {
  const [failed, setFailed] = useState(false);
  if (failed || !src) return <span className="custom-emoji-missing">{alt}</span>;
  return <img className="emoji custom-emoji" src={src} alt={alt} title={title} draggable={false} onError={() => setFailed(true)} />;
}

function MarkdownImage({ src, alt, className, title, ...rest }) {
  const localAttachments = useContext(LocalAttachmentsContext);
  // Emoji images from rehypeTwemoji, not attachments.
  if (rest['data-custom-emoji'] != null) return <CustomEmojiImage src={src} alt={alt} title={title} />;
  if (className === 'emoji') {
    return <img className="emoji" src={src} alt={alt} title={title} draggable={false} />;
  }
  return <Attachment src={src} alt={alt} localAttachments={localAttachments} />;
}

// A link. A bare link to a guild channel (channelLink, as Copy Link gives it) is drawn as that
// channel's mention for those who can see the channel, and stays a link for everyone else.
// Other links always open in a new tab (the desktop app: the browser): following one in the
// app's own page would unload it, and LiveKit leaves voice on unload, even when Electron then
// cancels the navigation. A link to one of the app's own pages (appPathOf: a guild, channel,
// event, invite...) opens in place instead, in every app, unless clicked with Ctrl, Shift or
// the middle button.
function MarkdownLink({ node, href, children, ...rest }) {
  const link = <AppAwareLink href={href} {...rest}>{children}</AppAwareLink>;
  const target = parseChannelLink(href);
  const text = node?.children?.length === 1 ? node.children[0].value : null;
  if (!target || text !== href) return link;
  return <ChannelMention id={target.channelId} guildId={target.guildId} unknown={link} />;
}

function AppAwareLink({ href, children, ...rest }) {
  const path = appPathOf(href);
  const inRouter = useInRouterContext();
  if (path && inRouter) return <InAppLink href={href} path={path} {...rest}>{children}</InAppLink>;
  return <a href={href} {...rest} target="_blank" rel="noopener noreferrer">{children}</a>;
}

function InAppLink({ href, path, children, ...rest }) {
  const navigate = useNavigate();
  const onClick = (e) => {
    if (e.defaultPrevented || e.button !== 0 || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
    e.preventDefault();
    navigate(path);
  };
  return <a href={href} {...rest} target="_blank" rel="noopener noreferrer" onClick={onClick}>{children}</a>;
}

const markdownComponents = { a: MarkdownLink, img: MarkdownImage, span: MarkdownSpan, pre: CodeBlock };
// Discord's flavour: GFM for strikethrough and bare links, then remarkDiscord.
const remarkPlugins = [remarkGfm, remarkDiscord, remarkEmoji];

// react-markdown blanks URLs with unknown schemes; let draft placeholders through so
// pending messages can show their attachments while uploading.
function urlTransform(url) {
  return placeholderIdFromUrl(url) !== null ? url : defaultUrlTransform(url);
}

// The rehype plugins for an emoji index and object store: one list for every message, so the
// drawn markdown below can be kept per list.
const pluginLists = new WeakMap();
const noIndex = {};
function messageRehypePlugins(emojiIndex, s3Endpoint) {
  const key = emojiIndex ?? noIndex;
  if (!pluginLists.has(key)) pluginLists.set(key, new Map());
  const lists = pluginLists.get(key);
  if (!lists.has(s3Endpoint)) lists.set(s3Endpoint, [rehypeHighlightShared, rehypeTightLists, rehypeMentions, rehypeTwemoji(emojiIndex, s3Endpoint)]);
  return lists.get(s3Endpoint);
}

// Drawn markdown (React elements, which can be drawn again anywhere) by text, per plugin list.
// Parsing is the costliest part of drawing a message, and memo only helps while a list stays
// open: switching channels or chats used to parse every message again (a phone felt it).
// What differs between readers or over time (names, mentions, attachments being uploaded) is
// read from context when the elements are drawn, so the same text always gives the same elements.
// (react-markdown's component is a plain function, without hooks, so it can be called here.)
const MARKDOWN_CACHE_SIZE = 2000;
const drawnMarkdown = new WeakMap();
function drawMarkdown(text, rehypePlugins) {
  if (!drawnMarkdown.has(rehypePlugins)) drawnMarkdown.set(rehypePlugins, new Map());
  const cache = drawnMarkdown.get(rehypePlugins);
  let drawn = cache.get(text);
  if (drawn) {
    cache.delete(text); // most recently used last
  } else {
    drawn = ReactMarkdown({ children: text, remarkPlugins, rehypePlugins, urlTransform, components: markdownComponents });
    if (cache.size >= MARKDOWN_CACHE_SIZE) cache.delete(cache.keys().next().value);
  }
  cache.set(text, drawn);
  return drawn;
}

// Markdown with Discord's flavour and our plugins. Text with nothing for markdown to do (most
// embed fields) skips the parser: it would draw the same paragraph (isPlainText).
function MarkdownBody({ text, rehypePlugins }) {
  if (isPlainText(text)) return <p>{text}</p>;
  return drawMarkdown(text, rehypePlugins);
}

// A message's text as markdown (attachments, emoji, mentions, spoilers). `rehypePlugins` and
// `mentions` come from useMessageMarkdown, kept stable so the markdown isn't redone needlessly.
// Memoised: parsing markdown is the costliest part of drawing a message, and rows redraw on
// every hover, page load or name change.
const MessageMarkdown = memo(function MessageMarkdown({ text, localAttachments, rehypePlugins, mentions }) {
  return (
    <LocalAttachmentsContext.Provider value={localAttachments ?? null}>
      <MentionContext.Provider value={mentions}>
        <MarkdownBody text={text} rehypePlugins={rehypePlugins} />
      </MentionContext.Provider>
    </LocalAttachmentsContext.Provider>
  );
});

// A webhook's or a bot's embeds and files (people's messages have none), then the link
// previews the server made in a guild (server/linkPreviews.js; not those for links UrlPreviews
// draws itself), unless Discord's SUPPRESS_EMBEDS is set ("Remove previews", or a webhook or
// bot asked). Markdown in embeds is drawn like the message's own text.
// Memoised like MessageMarkdown: an embed can hold a dozen bits of markdown.
// `onRemove(messageId, event)`: the X beside each link preview (the sender's own embeds have none).
const EmbedParts = memo(function EmbedParts({ embeds: sent, linkEmbeds, attachments, flags, rehypePlugins, mentions, messageId, onRemove }) {
  if (!sent?.length && !attachments?.length && !linkEmbeds?.length) return null;
  const renderMarkdown = (text) => (
    <MentionContext.Provider value={mentions}>
      <MarkdownBody text={text} rehypePlugins={rehypePlugins} />
    </MentionContext.Provider>
  );
  const embeds = flags & SUPPRESS_EMBEDS ? [] : sent ?? [];
  const previews = flags & SUPPRESS_EMBEDS ? [] : (linkEmbeds ?? []).filter((e) => !drawnByApp(e.url));
  return (
    <>
      <MessageEmbeds embeds={embeds} renderMarkdown={renderMarkdown} ownUrls={attachments?.map((a) => a.url)} />
      {/* Files an embed shows (attachment://…) aren't shown again, as in Discord. */}
      <MessageFiles attachments={attachments} shownElsewhere={embeds.flatMap((e) => [e.image?.url, e.thumbnail?.url])} />
      <MessageEmbeds embeds={previews} links onRemove={onRemove ? (event) => onRemove(messageId, event) : undefined} />
    </>
  );
});

// Documents (document channels) are full markdown (remarkDocument: tables, task lists, every
// heading level), drawn with the same mentions, emoji, spoilers and attachments as messages.
const documentRemarkPlugins = [remarkGfm, remarkDocument, remarkEmoji];

export const DocumentMarkdown = memo(function DocumentMarkdown({ text, user, s3Endpoint, reactionNames, mentionRoles, myRoleIds }) {
  const emojiIndex = useEmojiIndex();
  const rehypePlugins = messageRehypePlugins(emojiIndex, s3Endpoint);
  const mentions = useMemo(
    () => ({ names: reactionNames, roles: mentionRoles, meId: user.id, myRoleIds, everyone: false }),
    [reactionNames, mentionRoles, user.id, myRoleIds]
  );
  return (
    <div className="document-body dm-message-content">
      <MentionContext.Provider value={mentions}>
        <ReactMarkdown remarkPlugins={documentRemarkPlugins} rehypePlugins={rehypePlugins} urlTransform={defaultUrlTransform} components={markdownComponents}>
          {text}
        </ReactMarkdown>
      </MentionContext.Provider>
    </div>
  );
});

// A forwarded message (utils/forwardMarkup.js), as Discord's: "Forwarded", what it forwards
// beside a bar, and when that was first sent. `forward` is parseForward's (memoised by the row).
const ForwardedMessage = memo(function ForwardedMessage({ forward, rehypePlugins, mentions }) {
  return (
    <div className="message-forward">
      <div className="message-forward-label"><Icon icon={faShare} /> {t('chat.forward.label')}</div>
      <MessageMarkdown text={forward.content} rehypePlugins={rehypePlugins} mentions={mentions} />
      {forward.at != null && (
        <small className="message-forward-time" title={formatDateTime(forward.at * 1000, { seconds: true })}>
          {formatDateTime(forward.at * 1000)}
        </small>
      )}
    </div>
  );
});

// What MessageMarkdown and EmbedParts take from a message (only what they draw, so memo works).
const markdownProps = (msg) => ({ text: msg.plaintext, localAttachments: msg.localAttachments });
const embedProps = (msg) => ({ embeds: msg.embeds, linkEmbeds: msg.link_embeds, attachments: msg.attachments, flags: msg.flags });

// A message's content on its own, outside the chat (the pinned messages list): as in the chat,
// without the menu, editor or reactions.
export function MessageContent({ msg, user, s3Endpoint, reactionNames, mentionRoles, myRoleIds }) {
  const emojiIndex = useEmojiIndex();
  const rehypePlugins = messageRehypePlugins(emojiIndex, s3Endpoint);
  const mentions = useMemo(
    () => ({ names: reactionNames, roles: mentionRoles, meId: user.id, myRoleIds, everyone: Boolean(msg.mention_everyone) }),
    [reactionNames, mentionRoles, user.id, myRoleIds, msg.mention_everyone]
  );
  const poll = useMemo(() => parsePoll(msg.plaintext), [msg.plaintext]);
  const forward = useMemo(() => parseForward(msg.plaintext), [msg.plaintext]);
  // A message that's only a GIF site's link shows its GIF, not the link (as Discord does).
  const gifOnly = usePrivacyPrefs().showLinkPreviews && isGifLinkOnly(msg.plaintext, msg.link_embeds, msg.flags);
  return (
    <div className={`dm-message-content${isEmojiOnly(msg.plaintext, emojiIndex) ? ' emoji-only' : ''}`} data-image-gallery="">
      {poll
        ? <Poll poll={poll} reactions={msg.reactions} userId={user.id} authorId={msg.sender_id} names={reactionNames} sentAt={msg.timestamp} hiddenVoters={msg.hidden_voters} />
        : forward
          ? <ForwardedMessage forward={forward} rehypePlugins={rehypePlugins} mentions={mentions} />
          : !gifOnly && <MessageMarkdown {...markdownProps(msg)} rehypePlugins={rehypePlugins} mentions={mentions} />}
      <EmbedParts {...embedProps(msg)} rehypePlugins={rehypePlugins} mentions={mentions} />
    </div>
  );
}

// One message (with its reply snippet, hover menu, right-click menu and inline editor). `grouped`: it follows
// another of the same person's (continuesGroup), so no avatar, name or date, just the time
// when hovered.
// The hover menu's one-click reactions: the three emoji you react with most (quickReactions), left of
// its buttons, as Discord's. One you've already reacted with is taken back off.
const HOVER_QUICK_REACTIONS = 3;
function HoverQuickReactions({ msg, userId, onToggle }) {
  const index = useEmojiIndex();
  const custom = useCustomEmoji();
  if (!index) return null;
  const mine = new Set((msg.reactions ?? []).filter((r) => r.user_id === userId).map((r) => r.emoji));
  return (
    <>
      {quickReactions(index, HOVER_QUICK_REACTIONS, custom).map(({ id, text, name, title, alt, src }) => (
        <button
          key={id}
          type="button"
          className={`quick-reaction-button${mine.has(text) ? ' mine' : ''}`}
          aria-label={t('chat.messageMenu.reactWith', { name })}
          aria-pressed={mine.has(text)}
          title={title}
          onClick={() => onToggle(text)}
        >
          <img className="emoji" src={src} alt={alt} draggable={false} />
        </button>
      ))}
      <span className="message-menu-separator" aria-hidden="true" />
    </>
  );
}

// Whether `userId` has reacted to `msg` with `emoji` (one they have can always be taken off).
function hasMyReaction(msg, userId, emoji) {
  return (msg.reactions ?? []).some((r) => r.user_id === userId && r.emoji === emoji);
}

// Memoised: MessageList gives each row only what concerns it (whether its menu shows, it's
// focused, edited or replied to) and the same functions every render, so a row redraws only
// when its message or what it shows changes, not on every hover, picker, reply or new message.
const MessageRow = memo(function MessageRow({
  msg,
  grouped = false,
  onOpenProfile,
  user,
  s3Endpoint,
  // The hover menu shows (desktop): it's hovered, or focused.
  menuOpen = false,
  setHoveredMsgId,
  handleEdit,
  handleDelete,
  handleReply,
  // Forward (ForwardDialog, ChatPane), for messages that can be (forwardSource).
  onForward,
  // Sends a message that couldn't be sent again (ChatPane).
  onRetrySend,
  // Being edited in place, starting from `editingMessageContent`, with `editSuggestions`
  // (InlineMessageEdit's suggestFrom).
  editing = false,
  editingMessageContent,
  editSuggestions,
  setEditingMessageContent,
  setEditingMessageId,
  handleSaveEdit,
  isMobile,
  editRef,
  maxPlaintextLength,
  onToggleReaction,
  onOpenReactionPicker,
  onVote,
  onAddPollAnswer,
  onRemovePollAnswer,
  onEndPoll,
  onRevealPoll,
  onJumpToMessage,
  reactionNames,
  onOpenActions,
  onOpenMenu,
  // A picker or menu is open for it: it stays highlighted with its menu showing.
  focused = false,
  // It's being replied to (the composer's "Replying to"): marked until that's sent.
  replying = false,
  canModerate = false,
  canAddReactions = true,
  canPin = false,
  onTogglePin,
  // "edited" opens the message's edit history (EditHistoryDialog, ChatPane).
  onShowEdits,
  // Desktop: the X beside link previews, for those `canRemovePreviews(msg)` says may (ChatPane).
  canRemovePreviews,
  removePreviewsById,
  onRemovePreviews,
  nameColors,
  mentionRoles,
  myRoleIds,
  encrypted = true,
  // Sending messages (a guild channel's Send Messages): also adding answers to open polls.
  canReply = true,
}) {
  const emojiIndex = useEmojiIndex();
  useDateFormat(); // redraws the times when Settings → Date & time changes
  // Settings → Appearance → Message display: compact rows have no picture, a short time and
  // the name on every line (utils/messageDisplay.js; laid out in dms.css, COMPACT MESSAGES).
  const compact = useMessageDisplay() === 'compact';
  useProfiles(); // and names when someone changes theirs
  // A webhook's message (guilds): its own name and picture as sent, no person behind it.
  const webhook = Boolean(msg.webhook_id);
  // A message from a history import (ImportedMessage.jsx): linked to a member (drawn as them,
  // with the archive's name when it differs) or not (the archive's name and picture).
  const imported = msg.imported ?? null;
  const archiveAuthor = imported && !imported.author.mapped;
  const senderName = webhook ? msg.webhook_name : archiveAuthor ? imported.author.name : displayName(msg.sender_id, msg.sender_username);
  const archiveName = imported?.author.mapped && imported.author.name !== senderName ? imported.author.name : null;
  // A name or avatar opens that person's profile card, or a webhook's its WebhookCard.
  const opens = (person) => (onOpenProfile ? {
    role: 'button',
    tabIndex: 0,
    onClick: (e) => { e.stopPropagation(); onOpenProfile(person, e.currentTarget.getBoundingClientRect()); },
    onKeyDown: (e) => { if (e.key === 'Enter') onOpenProfile(person, e.currentTarget.getBoundingClientRect()); },
  } : {});
  const profileProps = (id, username) => (onOpenProfile && !webhook && !archiveAuthor ? { 'data-user-id': id, ...opens({ id, username }) } : {});
  // An unlinked archive author's name or picture: their card (ImportedAuthorCard).
  const archiveProps = archiveAuthor ? opens({ imported: { ...imported.author, imported } }) : {};
  // A webhook's name or picture: its right-click menu blocks it (PageMenus).
  const webhookProps = webhook ? {
    'data-webhook-id': msg.webhook_id,
    'data-webhook-name': senderName,
    ...opens({ webhook: { id: msg.webhook_id, name: senderName, avatar: msg.webhook_avatar } }),
  } : {};
  // A bot's ephemeral reply (only you see it, until you reload): nothing to do to it but
  // dismiss it, so no menus, reactions or replies. A deferred reply shows "thinking…".
  const ephemeral = isEphemeral(msg);
  const thinking = isThinking(msg);
  const removable = Boolean(onRemovePreviews && canRemovePreviews?.(msg)) && !ephemeral;
  // Mobile: touch and hold opens the message's action sheet (there's no hover there), or on a
  // person (the author's picture or name, a mention) their menu (utils/personMenu.js).
  const longPress = useLongPress((target) => {
    const person = target?.closest?.('[data-user-id]');
    if (person) openPersonMenu(person.dataset.userId);
    else onOpenActions(msg);
  }, { enabled: isMobile && Boolean(onOpenActions) && !ephemeral });
  // Desktop: right-clicking opens its menu, except on a picture, a link, selected text or a
  // text box (editing it), which have their own (PageMenus).
  const onContextMenu = !isMobile && onOpenMenu && !ephemeral ? (e) => {
    if (pageMenuTarget(e.target, document.getSelection()?.toString() ?? '')) return;
    e.preventDefault();
    onOpenMenu(msg, { left: e.clientX, right: e.clientX, top: e.clientY, bottom: e.clientY });
  } : undefined;
  // Stable per emoji index (a new plugin list every render would re-run markdown needlessly).
  const rehypePlugins = messageRehypePlugins(emojiIndex, s3Endpoint);

  const mentions = useMemo(
    () => ({ names: reactionNames, roles: mentionRoles, meId: user.id, myRoleIds, everyone: Boolean(msg.mention_everyone) }),
    [reactionNames, mentionRoles, user.id, myRoleIds, msg.mention_everyone]
  );
  const mentionsMe = isForMe(msg, user.id, myRoleIds);
  const mentionChannels = useContext(ChannelMentionContext)?.channels;
  const poll = useMemo(() => parsePoll(msg.plaintext), [msg.plaintext]);
  const forward = useMemo(() => parseForward(msg.plaintext), [msg.plaintext]);
  // A message that's only a GIF site's link shows its GIF, not the link (as Discord does).
  const gifOnly = usePrivacyPrefs().showLinkPreviews && isGifLinkOnly(msg.plaintext, msg.link_embeds, msg.flags);

  // Not before the server has the message (it has no id yet).
  const sent = msg.status !== 'pending' && msg.status !== 'failed';
  const canReact = Boolean(onToggleReaction) && sent && !ephemeral;
  const pinned = Boolean(msg.pinned_at);
  // Settings → Appearance → Double-click on a message (per device, utils/messageDoubleClick.js):
  // nothing, reply, or toggle your reaction with the chosen emoji. A double tap on a phone too.
  const doubleClick = useMessageDoubleClick();
  const doubleClickDoes = !sent || ephemeral || editing ? null
    : doubleClick.action === 'reply' && canReply ? () => handleReply(msg)
      : doubleClick.action === 'react' && canReact && (canAddReactions || hasMyReaction(msg, user.id, doubleClick.emoji))
        ? () => onToggleReaction(msg, doubleClick.emoji)
        : null;
  const doubleTap = useDoubleTap(() => doubleClickDoes?.(), { enabled: Boolean(doubleClickDoes) });
  // Pinned: a pin by the time (or after the text, without a header).
  const pinMark = pinned ? (
    <Icon icon={faThumbtack} className="message-pinned" title={t('chat.message.pinned')} aria-label={t('chat.message.pinned')} />
  ) : null;

  // "edited", as a button opening the earlier versions (computers only: phones open them from
  // the long-press sheet, so a tap on the message never opens them by accident).
  const showEdits = onShowEdits && !isMobile && hasEditHistory(msg) ? () => onShowEdits(msg) : null;
  const editedLabel = (text) => (showEdits ? (
    <button type="button" className="message-edited-button" title={t('chat.message.showEdits')} onClick={(e) => { e.stopPropagation(); showEdits(); }}>
      {text}
    </button>
  ) : text);

  const parent = msg.parent_message_id
    ? {
      id: msg.parent_message_id,
      plaintext: msg.parent_plaintext,
      sender_username: msg.parent_username,
      sender_id: msg.parent_sender_id,
      // A webhook's message (no user): the name and picture that message was sent with.
      webhook_id: msg.parent_webhook_id ?? null,
      webhook_avatar: msg.parent_webhook_avatar ?? null,
      // An imported message by an unlinked archive author: their name and picture.
      archive: msg.parent_import_id != null && msg.parent_sender_id == null,
      archive_avatar: msg.parent_import_avatar ?? null,
    }
    : null;
  const parentName = parent && (parent.webhook_id || parent.archive ? parent.sender_username : displayName(parent.sender_id, parent.sender_username));

  return (
    <div
      className={`each-dm-message-wrapper ${msg.sender_id === user.id ? 'sent' : 'received'}${focused ? ' focused' : ''}${replying ? ' replying' : ''}${mentionsMe ? ' mentioned' : ''}${grouped ? ' grouped' : ''}${ephemeral ? ' ephemeral' : ''}`}
      data-msg-id={msg.id}
      onMouseEnter={() => setHoveredMsgId(msg.id)}
      onMouseLeave={() => setHoveredMsgId(null)}
      onContextMenu={onContextMenu}
      onClick={(e) => {
        if (cannotHover()) flashRow(e.currentTarget, 'tap-highlight');
        doubleTap.tap(e);
      }}
      {...longPress}
      {...doubleTap.props}
    >
      <InteractionHeader interaction={msg.interaction} />
      {parent && (
        <div className="reply-snippet">
          {parent.webhook_id ? (
            // As the message's own picture: maybe another site's, so no referrer.
            <img
              className="reply-avatar"
              src={parent.webhook_avatar || defaultAvatar}
              alt={parentName}
              referrerPolicy="no-referrer"
              draggable={false}
              onError={(e) => { e.currentTarget.src = defaultAvatar; }}
              data-webhook-id={parent.webhook_id}
              data-webhook-name={parentName}
            />
          ) : parent.archive ? (
            <ImportedAvatar name={parentName} src={parent.archive_avatar} className="reply-avatar" />
          ) : (
            <Avatar userId={parent.sender_id} alt={parentName} className="reply-avatar" />
          )}
          <span className="reply-author" style={{ color: parent.webhook_id || parent.archive ? undefined : nameColors?.[parent.sender_id] }}>{parentName}</span>
          <span
            className="reply-preview"
            onClick={() => onJumpToMessage?.(msg.parent_message_id)}
          >
            {/* A reply to a "poll ended" row (no text of its own; its author is the poll's). */}
            {msg.parent_system === 'poll_end' ? (
              <><Icon icon={faSquarePollHorizontal} className="reply-poll-end-icon" />{t('chat.pollEnd.replyPreview')}</>
            ) : (
              /* One line (CSS cuts it with "…" where it runs out of room); the start is plenty. */
              mentionsToText(customEmojiToText(hideSpoilers(summarizeAttachments(parent.plaintext))), reactionNames, mentionRoles, mentionChannels)
                ?.replace(/\s+/g, ' ').trim().slice(0, 300) || "…"
            )}
          </span>
        </div>
      )}

      {menuOpen && !isMobile && !ephemeral && (
        <div className="message-menu" ref={placeMessageMenu}>
          {canReact && canAddReactions && (
            <HoverQuickReactions msg={msg} userId={user.id} onToggle={(emoji) => onToggleReaction(msg, emoji)} />
          )}
          {canReact && canAddReactions && (
            <button
              className="icon-button"
              aria-label={t('chat.reactions.add')}
              // Keep an open picker's outside-click handler from closing it before this toggles it.
              onMouseDown={(e) => e.stopPropagation()}
              onClick={(e) => onOpenReactionPicker(msg, e.currentTarget)}
            >
              <Icon icon={faFaceSmile} title={t('chat.reactions.add')} />
            </button>
          )}
          {canPin && sent && onTogglePin && (
            <button className={`icon-button pin-button${pinned ? ' active' : ''}`} onClick={() => onTogglePin(msg)}>
              <Icon icon={faThumbtack} title={pinned ? t('common.unpin') : t('common.pin')} />
            </button>
          )}
          {/* A closed poll, a voice message, a forward and an imported message can't be edited. */}
          {sent && msg.sender_id === user.id && !imported && !(poll && pollEnded(poll, msg.timestamp)) && !isVoiceMessage(msg.plaintext) && !forward && (
            <button className="icon-button" onClick={() => handleEdit(msg)}>
              <Icon icon={faEdit} title={t('common.edit')} />
            </button>
          )}
          {sent && (
            <button className="icon-button" onClick={() => handleReply(msg)}>
              <Icon icon={faReply} title={t('common.reply')} />
            </button>
          )}
          {onForward && forwardSource(msg) && (
            <button className="icon-button" onClick={() => onForward(msg)}>
              <Icon icon={faShare} title={t('chat.messageMenu.forward')} />
            </button>
          )}
          {(msg.sender_id === user.id || canModerate) && (
            <button
              className="icon-button trash-button"
              // Shift+click deletes without asking (ChatPane).
              onClick={(e) => handleDelete(msg, e)}
            >
              <Icon icon={faTrash} title={t('common.delete')} />
            </button>
          )}
        </div>
      )}

      <div
        className={`
          dm-message message
          ${msg.sender_id === user.id ? 'sent' : 'received'}
          ${msg.status === 'pending' ? 'pending' : ''}
          ${msg.status === 'failed' ? 'failed' : ''}
        `}
      >
        {grouped ? (
          <>
            <small className="message-hover-time" title={formatDateTime(msg.timestamp * 1000, { seconds: true })}>
              {formatTime(msg.timestamp * 1000)}
            </small>
            {compact && (
              <><strong className="message-author" style={{ color: webhook || archiveAuthor ? undefined : nameColors?.[msg.sender_id] }} {...profileProps(msg.sender_id, msg.sender_username)} {...webhookProps} {...archiveProps}>{senderName}</strong>{' '}</>
            )}
          </>
        ) : (
        <>
        {compact && (
          <small className="message-compact-time" title={formatDateTime(msg.timestamp * 1000, { seconds: true })}>
            {formatTime(msg.timestamp * 1000)}
          </small>
        )}
        {compact ? null : webhook ? (
          // Its picture may be another site's (a webhook's avatar_url): no referrer.
          <img
            className="message-avatar"
            src={msg.webhook_avatar || defaultAvatar}
            alt={senderName}
            referrerPolicy="no-referrer"
            draggable={false}
            onError={(e) => { e.currentTarget.src = defaultAvatar; }}
            {...webhookProps}
          />
        ) : archiveAuthor ? (
          <ImportedAvatar name={senderName} src={imported.author.avatar} className="message-avatar" {...archiveProps} />
        ) : (
          <Avatar
            userId={msg.sender_id}
            alt={senderName}
            className="message-avatar"
            {...profileProps(msg.sender_id, msg.sender_username)}
          />
        )}
        <strong className="message-author" style={{ color: webhook || archiveAuthor ? undefined : nameColors?.[msg.sender_id] }} {...profileProps(msg.sender_id, msg.sender_username)} {...webhookProps} {...archiveProps}>{senderName}</strong>{' '}
        {webhook && <span className="app-tag" title={t('chat.message.webhookTitle')}>{t('chat.message.webhookTag')}</span>}{webhook && ' '}
        {msg.sender_bot ? <><span className="app-tag" title={t('chat.message.botTitle')}>{t('chat.message.botTag')}</span>{' '}</> : null}
        {imported && <><ImportTag imported={imported} authorName={senderName} />{' '}</>}
        {archiveName && <><span className="imported-as">{t('chat.imported.as', { name: archiveName })}</span>{' '}</>}

        <small>
          {/* Compact: the time is in the left column already. */}
          {!compact && <span title={formatDateTime(msg.timestamp * 1000, { seconds: true })}>{formatDateTime(msg.timestamp * 1000)}</span>}
          {msg.edited ? <em style={{ marginLeft: compact ? 0 : '6px' }}>{editedLabel(t('chat.message.edited'))}</em> : null}
          {pinMark}
          {/* Group DMs: sent before messages were signed (the sender can't be verified), or a
              signature that doesn't match the sender. */}
          {msg.unsigned ? (
            <em className="message-signature unsigned" title={t('chat.message.unsignedTitle')}>{t('chat.message.unsigned')}</em>
          ) : null}
          {msg.unverified ? (
            <em className="message-signature unverified" title={t('chat.message.unverifiedTitle')}>{t('chat.message.unverified')}</em>
          ) : null}
          {/* DMs and groups: its header doesn't fit this row (delivered again, or moved). */}
          {msg.misplaced && !msg.unverified ? (
            <em className="message-signature unverified" title={t('chat.message.misplacedTitle')}>{t('chat.message.misplaced')}</em>
          ) : null}
        </small>
        </>
        )}

        {/* The image viewer steps through the images within this (utils/imageGallery.js). */}
        <div
          className={`dm-message-content${isEmojiOnly(msg.plaintext, emojiIndex) ? ' emoji-only' : ''}${grouped && (msg.edited || pinned) ? ' edited-inline' : ''}`}
          data-image-gallery=""
        >
          {editing ? (
            <InlineMessageEdit
              messageId={msg.id}
              editRef={editRef}
              initialText={editingMessageContent}
              mentionNames={reactionNames}
              mentionRoles={mentionRoles}
              maxLength={maxPlaintextLength}
              // Mobile: Enter is a new line; "save" below saves.
              submitOnEnter={!isMobile}
              s3Endpoint={s3Endpoint}
              suggestFrom={editSuggestions}
              onChange={setEditingMessageContent}
              onSave={() => handleSaveEdit(msg.id)}
              onCancel={() => setEditingMessageId(null)}
            />
          ) : poll ? (
            <Poll
              poll={poll}
              reactions={msg.reactions}
              userId={user.id}
              authorId={msg.sender_id}
              names={reactionNames}
              sentAt={msg.timestamp}
              canModerate={canModerate}
              onVote={canReact && onVote ? (optionIds) => onVote(msg, optionIds) : undefined}
              onAddAnswer={canReact && canReply && onAddPollAnswer ? (text) => onAddPollAnswer(msg, text) : undefined}
              onRemoveAnswer={canReact && onRemovePollAnswer ? (option) => onRemovePollAnswer(msg, option) : undefined}
              onEnd={sent && msg.sender_id === user.id && onEndPoll ? () => onEndPoll(msg) : undefined}
              hiddenVoters={msg.hidden_voters}
              onReveal={onRevealPoll ? () => onRevealPoll(msg.id) : undefined}
            />
          ) : thinking ? (
            <ThinkingLine botName={senderName} />
          ) : forward ? (
            <ForwardedMessage forward={forward} rehypePlugins={rehypePlugins} mentions={mentions} />
          ) : gifOnly ? null : (
            <MessageMarkdown {...markdownProps(msg)} rehypePlugins={rehypePlugins} mentions={mentions} />
          )}
          {/* Without a header to carry it, "edited" goes after the text. */}
          {grouped && msg.edited && !editing ? <small className="message-edited">{editedLabel(t('chat.message.editedInline'))}</small> : null}
          {grouped && !editing ? pinMark : null}

          <EmbedParts
            {...embedProps(msg)}
            rehypePlugins={rehypePlugins}
            mentions={mentions}
            messageId={msg.id}
            onRemove={removable ? removePreviewsById : undefined}
          />
          <MessageComponents messageId={msg.id} channelId={msg.channel_id} components={msg.components} names={reactionNames} roles={mentionRoles} />

          {!poll && !(msg.flags & SUPPRESS_EMBEDS) && <UrlPreviews text={forward ? forward.content : msg.plaintext} encrypted={encrypted} onRemove={removable ? (e) => onRemovePreviews(msg, e) : undefined} />}
        </div>

        {msg.thread && msg.system == null && <ThreadSummary thread={msg.thread} />}

        {/* Couldn't be sent (kept by ChatPane's useUnsentMessages until it's sent or deleted). */}
        {msg.status === 'failed' && onRetrySend && (
          <div className="message-unsent" role="status">
            <span className="message-unsent-label"><Icon icon={faTriangleExclamation} />{t('chat.message.notSent')}</span>
            <button type="button" onClick={(e) => { e.stopPropagation(); onRetrySend(msg); }}>{t('chat.message.retry')}</button>
            <button type="button" onClick={(e) => { e.stopPropagation(); handleDelete(msg, e); }}>{t('common.delete')}</button>
          </div>
        )}

        {imported && <ImportedReactions reactions={msg.import_reactions} />}
        {canReact && (
          <MessageReactions
            reactions={msg.reactions}
            userId={user.id}
            names={reactionNames}
            onToggle={(emoji) => onToggleReaction(msg, emoji)}
            onAdd={canAddReactions ? (anchor) => onOpenReactionPicker(msg, anchor) : undefined}
          />
        )}
        {ephemeral && <EphemeralFooter messageId={msg.id} />}

      </div>
      {/* Mobile: shows from the right as the message is swiped left (useSwipeToReply). */}
      {isMobile && sent && !ephemeral && (
        <span className="swipe-reply-icon" aria-hidden="true">
          <Icon icon={faReply} />
        </span>
      )}
    </div>
  );
});

// A "poll ended" row (PollEndNotice) as a message you can react and reply to, as Discord's poll
// results: the hover menu (quick reactions, Add Reaction, Reply), the reactions under it, the
// right-click menu or long-press sheet (ChatPane leaves out what such a row can't do: edit, pin,
// delete...) and swiping to reply. Nothing at all when the notice isn't shown (pollEndRowPoll).
// Memoised like MessageRow, from the same props.
const PollEndRow = memo(function PollEndRow({
  msg,
  user,
  isMobile,
  menuOpen = false,
  focused = false,
  replying = false,
  setHoveredMsgId,
  handleReply,
  onToggleReaction,
  onOpenReactionPicker,
  onOpenActions,
  onOpenMenu,
  onJumpToMessage,
  reactionNames,
  canAddReactions = true,
  canReply = true,
}) {
  const shown = Boolean(pollEndRowPoll(msg));
  const longPress = useLongPress(() => onOpenActions(msg), { enabled: isMobile && Boolean(onOpenActions) && shown });
  if (!shown) return null;
  const canReact = Boolean(onToggleReaction);
  const onContextMenu = !isMobile && onOpenMenu ? (e) => {
    if (pageMenuTarget(e.target, document.getSelection()?.toString() ?? '')) return;
    e.preventDefault();
    onOpenMenu(msg, { left: e.clientX, right: e.clientX, top: e.clientY, bottom: e.clientY });
  } : undefined;
  const reacting = canReact && canAddReactions;
  return (
    <div
      className={`each-dm-message-wrapper poll-end-row${focused ? ' focused' : ''}${replying ? ' replying' : ''}`}
      data-msg-id={msg.id}
      onMouseEnter={() => setHoveredMsgId(msg.id)}
      onMouseLeave={() => setHoveredMsgId(null)}
      onContextMenu={onContextMenu}
      onClick={(e) => { if (cannotHover()) flashRow(e.currentTarget, 'tap-highlight'); }}
      {...longPress}
    >
      {menuOpen && !isMobile && (reacting || canReply) && (
        <div className="message-menu" ref={placeMessageMenu}>
          {reacting && <HoverQuickReactions msg={msg} userId={user.id} onToggle={(emoji) => onToggleReaction(msg, emoji)} />}
          {reacting && (
            <button
              className="icon-button"
              aria-label={t('chat.reactions.add')}
              onMouseDown={(e) => e.stopPropagation()}
              onClick={(e) => onOpenReactionPicker(msg, e.currentTarget)}
            >
              <Icon icon={faFaceSmile} title={t('chat.reactions.add')} />
            </button>
          )}
          {canReply && (
            <button className="icon-button" onClick={() => handleReply(msg)}>
              <Icon icon={faReply} title={t('common.reply')} />
            </button>
          )}
        </div>
      )}
      <PollEndNotice msg={msg} onJump={onJumpToMessage}>
        {canReact && (
          <MessageReactions
            reactions={msg.reactions}
            userId={user.id}
            names={reactionNames}
            onToggle={(emoji) => onToggleReaction(msg, emoji)}
            onAdd={canAddReactions ? (anchor) => onOpenReactionPicker(msg, anchor) : undefined}
          />
        )}
      </PollEndNotice>
      {isMobile && canReply && (
        <span className="swipe-reply-icon" aria-hidden="true">
          <Icon icon={faReply} />
        </span>
      )}
    </div>
  );
});

// How close to the top (in viewport heights) to start fetching older history, so it's
// usually in place before the user gets there.
const LOAD_OLDER_WITHIN_VIEWPORTS = 1.5;
// Within this many px of the bottom counts as "at the bottom" (keep following new messages),
// on top of the blank space under the newest message (the list's bottom padding): a finger
// scroll that stops anywhere in that space shows the newest message whole, so it's the bottom.
const PINNED_TOLERANCE_PX = 4;
// Scrolled more than this many viewport heights above the newest message, "You're viewing older
// messages · Jump to present" shows (as it always does after a jump into older history).
const JUMP_TO_PRESENT_AFTER_VIEWPORTS = 2;

const rowKey = (msg) => String(msg.clientKey ?? msg.id);

// The line with the date across the chat where a new day starts (startsNewDay).
function DayDivider({ time }) {
  useDateFormat(); // redraws when Settings → Date & time changes
  return (
    <div className="day-divider" role="separator">
      <span>{formatLongDate(time)}</span>
    </div>
  );
}

// Discord's red line above the first unread message, "New" at its end; with the date in the
// middle when a new day starts there too (one line instead of two).
function NewDivider({ time }) {
  useDateFormat();
  return (
    <div className="new-divider" role="separator" aria-label={t('chat.newDivider.label')}>
      <span className="new-divider-line" />
      {time != null && <span className="new-divider-date">{formatLongDate(time)}</span>}
      {time != null && <span className="new-divider-line" />}
      <span className="new-divider-pill" aria-hidden="true">{t('chat.newDivider.pill')}</span>
    </div>
  );
}

// Chrome/Firefox keep the visible content still when things above it change size or are
// inserted (CSS scroll anchoring). Safari doesn't, so there we do it ourselves.
const NATIVE_SCROLL_ANCHORING =
  typeof CSS !== 'undefined' && typeof CSS.supports === 'function' && CSS.supports('overflow-anchor', 'auto');

// A plain (non-virtualized) scrolling list. Virtualized lists have to guess the height of
// rows they haven't rendered and correct it afterwards, which shows as the content jumping
// while scrolling up; with every row rendered, the browser always knows the real layout.
export default function MessageList({
  messages,
  user,
  hasMore,
  loadMoreMessages,
  s3Endpoint,
  hoveredMsgId,
  setHoveredMsgId,
  handleEdit,
  handleDelete,
  handleReply,
  onForward,
  onRetrySend,
  editingMessageId,
  editingMessageContent,
  // What the edit box suggests: { people, roles, roleInfo, canMentionEveryone, channels }
  // (InlineMessageEdit).
  editSuggestions = null,
  setEditingMessageContent,
  setEditingMessageId,
  handleSaveEdit,
  isMobile,
  editRef,
  maxPlaintextLength,
  onToggleReaction,
  onOpenReactionPicker,
  onVote,
  onAddPollAnswer,
  onRemovePollAnswer,
  onEndPoll,
  onRevealPoll,
  onJumpToMessage,
  onShowPins,
  reactionNames,
  onOpenActions,
  onOpenMenu,
  focusedMsgId,
  replyingToId,
  canModerate,
  canAddReactions,
  canPin,
  onTogglePin,
  onShowEdits,
  canRemovePreviews,
  onRemovePreviews,
  nameColors,
  mentionRoles,
  myRoleIds,
  encrypted = true,
  canReply = true,
  head = null,
  newFrom = null,
  // Older history after a jump (useChannel's jumpTo): newer pages load as you near the bottom,
  // and the list doesn't stick to the bottom meanwhile.
  hasNewer = false,
  loadNewerMessages,
  // Jump to present while `hasNewer`: reload the newest page (useChannel's jumpToPresent).
  // Otherwise the newest messages are loaded and the list just scrolls down to them.
  onJumpToPresent,
}) {
  const scrollerRef = useRef(null);
  const contentRef = useRef(null);
  // People and webhooks you've blocked: their messages are collapsed (BlockedMessage).
  const blocked = useBlocked();
  const blockedWebhooks = useBlockedWebhookIds();
  // Following the newest message (true until the user scrolls away from the bottom).
  const pinnedToBottom = useRef(true);
  // The list's own height when last seen, to tell the list resizing apart from user scrolling.
  const lastListHeight = useRef(null);
  // scrollTop at the last scroll event, to tell the user scrolling up apart from content growing.
  const lastScrollTop = useRef(null);
  // Manual anchoring only: the first visible row and its position within the content.
  // Scrolling doesn't change that position; content changing above the row does, and that
  // difference is exactly how far to scroll to keep the row still.
  const anchor = useRef(null);
  // Scrolled far up from the newest message (JUMP_TO_PRESENT_AFTER_VIEWPORTS).
  const [farFromBottom, setFarFromBottom] = useState(false);

  const latest = useRef({ hasMore, loadMoreMessages, hasNewer, loadNewerMessages, messages, hoveredMsgId, setHoveredMsgId, isMobile, onRemovePreviews });
  latest.current = { hasMore, loadMoreMessages, hasNewer, loadNewerMessages, messages, hoveredMsgId, setHoveredMsgId, isMobile, onRemovePreviews };
  // The previews' X by message id, the same function every render, so memoised EmbedParts stay drawn.
  const removePreviewsById = useCallback((id, event) => {
    const msg = latest.current.messages.find((m) => m.id === id);
    if (msg) latest.current.onRemovePreviews?.(msg, event);
  }, []);

  // Where the mouse pointer is (null outside the window), for rehover.
  const pointer = useRef(null);
  useEffect(() => {
    const onMove = (e) => {
      pointer.current = { x: e.clientX, y: e.clientY, onMenu: Boolean(e.target.closest?.('.message-menu')) };
    };
    const onOut = (e) => { if (!e.relatedTarget) pointer.current = null; };
    window.addEventListener('mousemove', onMove, { passive: true });
    document.addEventListener('mouseout', onOut);
    return () => {
      window.removeEventListener('mousemove', onMove);
      document.removeEventListener('mouseout', onOut);
    };
  }, []);

  // The hover menu follows mouseenter/mouseleave, which only fire when the mouse moves: a row
  // that moves under a still pointer (the next one, after the hovered message is deleted) gets
  // no mouseenter, and a deleted row never says the mouse left it. So whenever the rows change
  // or shift, the hovered row is worked out again from where the pointer is. The menu sits
  // above its row, so when the pointer was on the menu of a message that's gone (deleted from
  // it), the menu goes to the message that took its place, just below the pointer: it shows
  // in the same spot, its Delete under the pointer again.
  const rehover = useCallback(() => {
    const at = pointer.current;
    const { messages: rows, hoveredMsgId: hovered, setHoveredMsgId: setHovered, isMobile: phone } = latest.current;
    if (!at || phone || !setHovered) return;
    let row = document.elementFromPoint(at.x, at.y)?.closest('[data-msg-id]');
    if (at.onMenu && hovered != null && !rows.some((each) => each.id === hovered)) {
      row = [...(scrollerRef.current?.querySelectorAll('[data-msg-id]') ?? [])].find((each) => {
        const { top } = each.getBoundingClientRect();
        return top >= at.y && top - at.y <= 48;
      }) ?? row;
    }
    const msg = row && scrollerRef.current?.contains(row)
      ? rows.find((each) => String(each.id) === row.dataset.msgId)
      : null;
    setHovered(msg ? msg.id : null);
  }, []);

  // The profile card open from a name or avatar: { user, anchor (rect) }.
  const [profileFor, setProfileFor] = useState(null);
  const closeProfile = useCallback(() => setProfileFor(null), []);
  // On a phone, straight to their full profile (no card: UserProfile). A webhook has no full
  // profile: its card, on phones too ({ webhook }).
  const openProfile = useCallback((person, anchor) => {
    if (person.webhook) setProfileFor({ webhook: person.webhook, anchor });
    // An unlinked archive author (history imports): their card, on phones too.
    else if (person.imported) setProfileFor({ imported: person.imported, anchor });
    else if (isMobile) openUserProfile(person.id);
    else setProfileFor({ user: person, anchor });
  }, [isMobile]);

  // Mobile: swiping a message left replies to it (where there's a message box to reply in).
  const repliable = (key) => {
    const msg = messages.find((each) => rowKey(each) === key);
    // Of the system rows, only "poll ended" ones take replies (PollEndRow).
    const replyable = !msg?.system || (msg.system === 'poll_end' && pollEndRowPoll(msg));
    return msg && replyable && !isEphemeral(msg) && msg.status !== 'pending' && msg.status !== 'failed' ? msg : null;
  };
  useSwipeToReply(scrollerRef, {
    enabled: isMobile && canReply,
    canReply: (key) => Boolean(repliable(key)),
    onReply: (key) => {
      const msg = repliable(key);
      if (msg) handleReply(msg);
    },
  });

  // The rows are memoised, so they get the same functions every render, which call the ones
  // given now; one not given stays missing (rows check for some).
  const handlers = {
    setHoveredMsgId, handleEdit, handleDelete, handleReply, setEditingMessageContent, setEditingMessageId,
    handleSaveEdit, onToggleReaction, onOpenReactionPicker, onVote, onAddPollAnswer, onRemovePollAnswer,
    onEndPoll, onRevealPoll, onJumpToMessage, onOpenActions, onOpenMenu, onTogglePin, onShowEdits, canRemovePreviews,
    onRemovePreviews, onRetrySend, onForward,
  };
  const latestHandlers = useRef(handlers);
  latestHandlers.current = handlers;
  const [stableHandlers] = useState(() => Object.fromEntries(Object.keys(handlers).map((name) => (
    [name, (...args) => latestHandlers.current[name](...args)]
  ))));
  const rowHandlers = Object.fromEntries(Object.keys(handlers).map((name) => [name, handlers[name] ? stableHandlers[name] : undefined]));

  const rowProps = {
    ...rowHandlers,
    onOpenProfile: openProfile,
    user,
    s3Endpoint,
    isMobile,
    editRef,
    maxPlaintextLength,
    reactionNames,
    canModerate,
    canAddReactions,
    canPin,
    removePreviewsById,
    nameColors,
    mentionRoles,
    myRoleIds,
    encrypted,
    canReply,
  };

  // What concerns one row of the list's state (MessageRow).
  const rowState = (msg) => {
    const editing = editingMessageId === msg.id;
    return {
      menuOpen: (focusedMsgId ?? hoveredMsgId) === msg.id,
      focused: focusedMsgId === msg.id,
      replying: replyingToId != null && replyingToId === msg.id,
      editing,
      editingMessageContent: editing ? editingMessageContent : null,
      editSuggestions: editing ? editSuggestions : null,
    };
  };

  // Start or stop following the newest message. While following, the browser's scroll
  // anchoring is off: it's there to keep history still while you read it, and at the bottom
  // it can pull the view up as rows above its anchor change (a burst of webhook embeds whose
  // pictures load), which would look like the user scrolling away.
  const follow = useCallback((on) => {
    pinnedToBottom.current = on;
    if (scrollerRef.current) scrollerRef.current.style.overflowAnchor = on ? 'none' : '';
  }, []);
  useLayoutEffect(() => follow(pinnedToBottom.current), [follow]);

  // How far from the very bottom still counts as at the bottom (PINNED_TOLERANCE_PX).
  const bottomSlack = useRef(PINNED_TOLERANCE_PX);
  const measureBottomSlack = useCallback(() => {
    const padding = contentRef.current ? parseFloat(getComputedStyle(contentRef.current).paddingBottom) : 0;
    bottomSlack.current = PINNED_TOLERANCE_PX + (Number.isFinite(padding) ? padding : 0);
  }, []);
  useLayoutEffect(measureBottomSlack, [measureBottomSlack]);

  const rememberAnchor = useCallback(() => {
    if (NATIVE_SCROLL_ANCHORING) return;
    const scroller = scrollerRef.current;
    if (!scroller) return;
    for (const row of contentRef.current.children) {
      if (row.offsetTop + row.offsetHeight > scroller.scrollTop) {
        anchor.current = { key: row.dataset.key, top: row.offsetTop };
        return;
      }
    }
    anchor.current = null;
  }, []);

  // Keep the view where it should be after the content changed: at the bottom if we're
  // following new messages, otherwise (without native anchoring) with the anchor row still.
  const keepAnchorInPlace = useCallback(() => {
    const scroller = scrollerRef.current;
    if (!scroller) return;
    if (pinnedToBottom.current) {
      scroller.scrollTop = scroller.scrollHeight;
      return;
    }
    if (NATIVE_SCROLL_ANCHORING) return;
    const saved = anchor.current;
    const row = saved && [...contentRef.current.children].find((el) => el.dataset.key === saved.key);
    if (!row) return;
    const drift = row.offsetTop - saved.top;
    if (Math.abs(drift) >= 1) scroller.scrollTop += drift;
  }, []);

  const maybeLoadOlder = useCallback(() => {
    const scroller = scrollerRef.current;
    const { hasMore: more, loadMoreMessages: load } = latest.current;
    if (!scroller || !more) return;
    if (scroller.scrollTop < scroller.clientHeight * LOAD_OLDER_WITHIN_VIEWPORTS) load();
  }, []);

  const maybeLoadNewer = useCallback(() => {
    const scroller = scrollerRef.current;
    const { hasNewer: more, loadNewerMessages: load } = latest.current;
    if (!scroller || !more || !load) return;
    const below = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight;
    if (below < scroller.clientHeight * LOAD_OLDER_WITHIN_VIEWPORTS) load();
  }, []);

  const measureFarFromBottom = useCallback(() => {
    const scroller = scrollerRef.current;
    if (!scroller) return;
    const below = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight;
    setFarFromBottom(below > scroller.clientHeight * JUMP_TO_PRESENT_AFTER_VIEWPORTS);
  }, []);

  const jumpToPresent = () => {
    if (latest.current.hasNewer) {
      onJumpToPresent?.();
      return;
    }
    follow(true);
    const scroller = scrollerRef.current;
    if (scroller) {
      scroller.scrollTop = scroller.scrollHeight;
      lastScrollTop.current = scroller.scrollTop;
    }
    setFarFromBottom(false);
  };

  // Older history after a jump isn't the bottom to follow.
  useLayoutEffect(() => {
    if (hasNewer) follow(false);
  }, [hasNewer, follow]);

  const handleScroll = () => {
    const scroller = scrollerRef.current;
    // The list itself just changed height (keyboard / mobile emoji panel). The browser's scroll
    // anchoring may nudge scrollTop, firing this before the ResizeObserver runs: that isn't
    // the user scrolling away, so stay at the bottom if we were there.
    const resized = lastListHeight.current !== null && scroller.clientHeight !== lastListHeight.current;
    lastListHeight.current = scroller.clientHeight;
    if (resized && pinnedToBottom.current) {
      scroller.scrollTop = scroller.scrollHeight;
      lastScrollTop.current = scroller.scrollTop;
      return;
    }
    // Only the user scrolling up stops the following. Scroll events run before ResizeObserver
    // in a frame, so the one from our own scroll to the bottom can find rows already taller
    // (embed pictures loading as a webhook posts) and a gap below: that's not leaving the bottom.
    const top = scroller.scrollTop;
    const atBottom = scroller.scrollHeight - top - scroller.clientHeight <= bottomSlack.current;
    const movedUp = lastScrollTop.current !== null && top < lastScrollTop.current - 1;
    lastScrollTop.current = top;
    follow(!latest.current.hasNewer && (atBottom || (pinnedToBottom.current && !movedUp)));
    if (pinnedToBottom.current && !atBottom) {
      scroller.scrollTop = scroller.scrollHeight;
      lastScrollTop.current = scroller.scrollTop;
    }
    // Content may have shifted since the anchor was recorded (e.g. an image above loaded in
    // the same frame as this scroll): correct that before recording the new position.
    if (!pinnedToBottom.current) keepAnchorInPlace();
    rememberAnchor();
    measureFarFromBottom();
    maybeLoadOlder();
    maybeLoadNewer();
  };

  // The last row's key, to notice a message added at the end.
  const lastRowKey = useRef(null);

  // After messages change (older page prepended, new message appended, …), before paint.
  useLayoutEffect(() => {
    const last = messages[messages.length - 1];
    const lastKey = last ? rowKey(last) : null;
    // Sending a message (it shows at once as pending) goes back to the bottom, like Discord.
    if (lastKey !== lastRowKey.current && last?.status === 'pending' && last.sender_id === user.id) {
      follow(true);
    }
    lastRowKey.current = lastKey;
    keepAnchorInPlace();
    rememberAnchor();
    measureFarFromBottom();
    // Keep fetching until the viewport is filled or history runs out.
    maybeLoadOlder();
    rehover();
  }, [messages, hasMore, user.id, follow, keepAnchorInPlace, rememberAnchor, measureFarFromBottom, maybeLoadOlder, rehover]);

  // Rows changing size (images/videos loading, code highlighting, edits), and the list itself
  // changing height (keyboard or mobile emoji panel opening). ResizeObserver callbacks run
  // after layout but before paint, so the correction is never seen.
  useEffect(() => {
    const observer = new ResizeObserver(() => {
      measureBottomSlack();
      keepAnchorInPlace();
      rememberAnchor();
      measureFarFromBottom();
      lastListHeight.current = scrollerRef.current?.clientHeight ?? null;
      rehover();
    });
    observer.observe(contentRef.current);
    observer.observe(scrollerRef.current);
    return () => observer.disconnect();
  }, [measureBottomSlack, keepAnchorInPlace, rememberAnchor, measureFarFromBottom, rehover]);

  // The "New" divider goes above the first message from `newFrom` on (useNewDivider).
  const newIndex = useMemo(
    () => (newFrom == null ? -1 : messages.findIndex((m) => Number.isInteger(m.id) && m.id >= newFrom)),
    [messages, newFrom]
  );

  return (
    <>
      <div
        className={`message-scroller${focusedMsgId != null ? ' has-focused-message' : ''}`}
        ref={scrollerRef}
        onScroll={handleScroll}
      >
        <div className="message-scroller-content" ref={contentRef}>
          {/* What comes before the first message (a thread's start), once history reaches it. */}
          {head && !hasMore && <div data-key="list-head">{head}</div>}
          {messages.map((msg, i) => (
            <div key={rowKey(msg)} data-key={rowKey(msg)}>
              {i === newIndex
                ? <NewDivider time={startsNewDay(messages[i - 1], msg, { hasMore }) ? rowTime(msg) : null} />
                : startsNewDay(messages[i - 1], msg, { hasMore }) && <DayDivider time={rowTime(msg)} />}
              {/* A poll's result when it closed, a pin, a call; group DMs: membership changes, between the messages. */}
              {msg.system === 'poll_end'
                ? <PollEndRow msg={msg} {...rowProps} {...rowState(msg)} />
                : msg.system === 'pin'
                ? <PinNotice msg={msg} onJump={onJumpToMessage} onShowPins={onShowPins} />
                : msg.system === 'call'
                ? <CallLogNotice msg={msg} meId={user?.id} />
                : msg.system === 'thread'
                ? <ThreadStartNotice msg={msg} />
                : msg.system === 'member_join' || msg.system === 'member_leave'
                ? <JoinLogNotice msg={msg} onOpenProfile={openProfile} />
                : msg.system
                ? <p className="message-system">{msg.text}</p>
                : (msg.webhook_id ? blockedWebhooks.has(Number(msg.webhook_id)) : blocked.has(Number(msg.sender_id)))
                ? <BlockedMessage><MessageRow msg={msg} grouped={false} {...rowProps} {...rowState(msg)} /></BlockedMessage>
                : <MessageRow msg={msg} grouped={i !== newIndex && continuesGroup(messages[i - 1], msg)} {...rowProps} {...rowState(msg)} />}
            </div>
          ))}
        </div>
        {profileFor && <ProfilePopover user={profileFor.user} webhook={profileFor.webhook} imported={profileFor.imported} anchor={profileFor.anchor} onClose={closeProfile} />}
      </div>
      {/* Over the bottom of the list (outside the scroller, so it adds no height to scroll). */}
      {(hasNewer || farFromBottom) && (
        <div className="jump-to-present" role="status">
          <span>{t('chat.pane.viewingOlder')}</span>
          <button type="button" onClick={jumpToPresent}>{t('chat.pane.jumpToPresent')}</button>
        </div>
      )}
    </>
  );
}
