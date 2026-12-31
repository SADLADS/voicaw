import React, { Suspense, lazy, useCallback, useContext, useEffect, useRef, useState } from 'react';
import { Link, useNavigate, useParams, useSearchParams } from 'react-router-dom';
import { Icon } from '../Icon';
import {
  faBell,
  faBellSlash,
  faCalendarDays,
  faCalendarPlus,
  faChevronDown,
  faChevronRight,
  faClapperboard,
  faClipboardList,
  faFolderPlus,
  faGear,
  faMessage,
  faPlus,
  faRightFromBracket,
  faTrophy,
  faUserPlus,
  faXmark,
} from '@fortawesome/free-solid-svg-icons';
import { ConfigContext, InteractionContext, LayoutContext } from '../../contexts';
import { showContent } from '../../utils/mobilePanes';
import { groupChannels } from '../../utils/guildDisplay';
import { deleteCategory, deleteChannel, leaveGuild, moveCategory, moveChannel } from '../../services/guildService';
import { useChannelDrag } from '../../hooks/useChannelDrag';
import { useVoiceMemberDrag } from '../../hooks/useVoiceMemberDrag';
import { moveVoiceMember } from '../../services/voiceService';
import { showErrorToast } from '../../services/toasts';
import UserAvatar from '../voice/UserAvatar';
import { createPortal } from 'react-dom';
import InviteDialog from './InviteDialog';
import ChannelDialog from './ChannelDialog';
import CategoryDialog from './CategoryDialog';
import ConfirmDialog from './ConfirmDialog';
import NotificationDialog from './NotificationDialog';
import AuditLogDialog from './AuditLogDialog';
import LeaderboardDialog from './LeaderboardDialog';
import { levelsOn } from '../../utils/levels';
import ChannelMenu from './ChannelMenu';
import ContextMenu from '../ContextMenu';
import { useBackClosesWhile } from '../../hooks/useBackCloses';
import { useLongPress } from '../../hooks/useLongPress';
import CategoryMenu from './CategoryMenu';
import CloneChannelDialog from './CloneChannelDialog';
import ChannelIcon from './ChannelIcon';
import VoiceChannelMembers from './VoiceChannelMembers';
import '../../assets/css/events.css';
import EventEmoji from '../events/EventEmoji';
import { useGuildEvents } from '../../hooks/useGuildEvents';
import { useEventHistory } from '../../hooks/useEventHistory';
import { occurrenceView } from '../../utils/eventRecurrence';
import { isEventDate } from '../../utils/inviteLinks';
import { canCreateEvents, eventColor } from '../../utils/eventDisplay';
import { dayKey, monthKey } from '../../utils/eventCalendar';
import { useVoice } from '../../hooks/useVoice';
import { useInFront } from '../../hooks/useInFront';
import { joinVoice } from '../../voice/voiceClient';
import { PERMISSIONS, has } from '../../utils/permissions';
import { t } from '../../i18n';

// Loaded when first opened, not with the app (Memory and start-up in docs/desktop-and-site.md).
const GuildSettingsDialog = lazy(() => import('./GuildSettingsDialog'));
const EventsDialog = lazy(() => import('../events/EventsDialog'));
const EventEditor = lazy(() => import('../events/EventEditor'));

const COLLAPSED_KEY = 'collapsedCategories';

function loadCollapsed() {
  try {
    return new Set(JSON.parse(localStorage.getItem(COLLAPSED_KEY) ?? '[]'));
  } catch {
    return new Set();
  }
}

// The Events dialog's view on opening: the Calendar tab, this month, today.
function freshEventsView() {
  const now = new Date();
  return { tab: 'calendar', month: monthKey(now), day: dayKey(now) };
}

// The guild's column next to the guild rail (like Discord): its name, with a menu (invite,
// settings, audit log, create channel/category, leave), then its channels, grouped in collapsible
// categories. Unread channels are bold; private ones have a lock; muted ones are dimmed, with a
// crossed-out bell. Right-clicking a channel or category (touch and hold on a phone) opens its
// menu (ChannelMenu, CategoryMenu: read, mute, notifications, copy link, edit, duplicate,
// delete...). What's offered follows the member's permissions (Manage Channels: edit buttons
// on hover (on a computer; a phone has only the menu), creating, dragging channels and
// categories into a new order (useChannelDrag: on a phone, hold then move); Create Invite;
// Manage Guild, Manage Roles or Ban Members: Guild Settings; View Audit Log: the audit log).

export default function GuildSidebar({ guild, user }) {
  const { channelId } = useParams();
  // A thread open beside the channel; an event to show (`?event=<id>`: links, notifications).
  const [searchParams, setSearchParams] = useSearchParams();
  const openThreadId = searchParams.get('thread');
  // A voice channel's chat is open beside it (GuildView).
  const voiceChatOpen = searchParams.get('chat') === '1';
  const eventParam = searchParams.get('event');
  const navigate = useNavigate();
  const { guildList } = useContext(LayoutContext);
  const { isMobile } = useContext(InteractionContext);
  const { voiceEnabled } = useContext(ConfigContext);
  const voice = useVoice();
  const inFront = useInFront();
  const [menuOpen, setMenuOpen] = useState(false);
  // { type: 'invite' | 'settings' | 'audit' | 'channel' | 'category' | 'clone' | 'deleteChannel' |
  //   'deleteCategory' | 'leave' | 'events' | 'eventEditor', ...props }
  const [dialog, setDialog] = useState(null);
  // The guild's scheduled events (Calendar, above the channels).
  const guildEvents = useGuildEvents(guild?.id ?? null, user.id);
  // What took place, for the calendar's past days (loaded as it shows them).
  const eventHistory = useEventHistory(guild?.id ?? null);
  // The Events dialog's { tab, month, day }: back to the calendar on today each time it opens.
  const [eventsView, setEventsView] = useState(freshEventsView);
  const [collapsed, setCollapsed] = useState(loadCollapsed);
  // The menu of a right-clicked or long-pressed channel or category ({ kind, id, anchor }).
  const [rowMenu, setRowMenu] = useState(null);
  const closeRowMenu = useCallback(() => setRowMenu(null), []);
  const menuRef = useRef(null);
  const { drag, listRef, dragProps } = useChannelDrag({
    guild,
    enabled: has(guild?.my_permissions, PERMISSIONS.MANAGE_CHANNELS),
    onLayout: guildList.upsertGuild,
    save: (move) => (move.kind === 'channel'
      ? moveChannel(guild.id, move.id, { categoryId: move.categoryId, beforeId: move.beforeId })
      : moveCategory(guild.id, move.id, move.beforeId)),
    onError: (err) => {
      console.warn('Failed to move', err);
      guildList.loadGuild(guild.id).catch(() => {});
    },
    onMenu: (item, anchor) => setRowMenu({ ...item, anchor }),
  });
  // The owner and Administrators drag people in voice onto another voice channel (on a computer).
  const { drag: memberDrag, dragProps: memberDragProps } = useVoiceMemberDrag({
    enabled: has(guild?.my_permissions, PERMISSIONS.ADMINISTRATOR) && voiceEnabled && !isMobile,
    listRef,
    move: (userId, toChannelId) => {
      moveVoiceMember(guild.id, userId, toChannelId)
        .catch((err) => showErrorToast(t('guilds.voice.moveFailed'), err));
    },
  });
  // Touch and hold on the list's empty space (not a row) opens its menu on a phone.
  const listPress = useLongPress(() => setRowMenu({ kind: 'list', anchor: { left: 0, right: 0, top: 0, bottom: 0 } }), { enabled: isMobile });
  const onListTouchStart = (e) => {
    if (e.target.closest?.('[data-drag-row], .guild-channel, .guild-channel-voice')) return;
    listPress.onTouchStart?.(e);
  };
  // The row being dragged follows the pointer.
  const dragged = (kind, id) => (drag?.kind === kind && drag.id === id
    ? { className: ' dragging', style: { transform: `translateY(${drag.dy}px)` } }
    : { className: '', style: undefined });

  // An event link opens the event, a repeating one's on its date (&on=) if it has one (and the
  // link's ?event= goes, so closing it stays closed).
  const hasGuild = Boolean(guild);
  const onParam = searchParams.get('on');
  useEffect(() => {
    if (!hasGuild || !/^\d+$/.test(eventParam ?? '')) return;
    setDialog({ type: 'events', eventId: Number(eventParam), on: isEventDate(onParam) ? onParam : null });
    setSearchParams((params) => {
      const next = new URLSearchParams(params);
      next.delete('event');
      next.delete('on');
      return next;
    }, { replace: true });
  }, [hasGuild, eventParam, onParam, setSearchParams]);

  // The menu closes with Back on a phone, and on any click outside it.
  useBackClosesWhile(isMobile && menuOpen, () => setMenuOpen(false), 'voicawMenu');
  useEffect(() => {
    if (!menuOpen) return undefined;
    const close = (e) => {
      if (!menuRef.current?.contains(e.target)) setMenuOpen(false);
    };
    document.addEventListener('mousedown', close);
    return () => document.removeEventListener('mousedown', close);
  }, [menuOpen]);

  if (!guild) {
    return <div id="guild-sidebar" className="guild-sidebar" aria-busy="true" />;
  }

  const isOwner = guild.owner === user.id;
  const can = (bit) => has(guild.my_permissions, bit);
  const managesChannels = can(PERMISSIONS.MANAGE_CHANNELS);
  const opensSettings = can(PERMISSIONS.MANAGE_GUILD) || can(PERMISSIONS.MANAGE_ROLES) ||
    can(PERMISSIONS.MANAGE_EMOJIS) || can(PERMISSIONS.BAN_MEMBERS);
  const guildUnread = guildList.unread.filter((u) => u.guild_id === guild.id);
  // A muted channel isn't unread (its mentions still count).
  const unreadChannels = new Set(guildUnread.filter((u) => !guildList.isMuted(u.channel_id)).map((u) => u.channel_id));
  const channelMentions = new Map(guildUnread.filter((u) => u.mentions > 0).map((u) => [u.channel_id, u.mentions]));
  const { uncategorized, categories } = groupChannels(guild);
  // The threads you've joined, under their channels (threads you haven't are in the channel's
  // thread list).
  const joinedThreads = (guild.threads ?? []).filter((th) => th.joined);
  const threadsOf = (channel) => joinedThreads.filter((th) => th.parent_id === channel.id);
  const hasUnreadThread = (channel) => threadsOf(channel).some((th) => unreadChannels.has(th.id) || channelMentions.has(th.id));
  // The row whose menu is open (gone if it was deleted meanwhile).
  const menuChannel = rowMenu?.kind === 'channel' ? guild.channels.find((c) => c.id === rowMenu.id) : null;
  const menuCategory = rowMenu?.kind === 'category' ? guild.categories.find((c) => c.id === rowMenu.id) : null;
  // The empty space's menu: making channels and categories, inviting.
  const listMenuItems = [
    ...(managesChannels ? [
      { key: 'create-channel', label: t('guilds.sidebar.createChannel'), icon: faPlus, onSelect: () => openDialog({ type: 'channel' }) },
      { key: 'create-category', label: t('guilds.sidebar.createCategory'), icon: faFolderPlus, onSelect: () => openDialog({ type: 'category' }) },
    ] : []),
    ...(can(PERMISSIONS.CREATE_INVITE) ? [{ key: 'invite', label: t('guilds.sidebar.invitePeople'), icon: faUserPlus, onSelect: () => openDialog({ type: 'invite' }) }] : []),
  ];
  const inVoice = voice.status !== 'idle' && voice.guildId === guild.id ? voice.channelId : null;
  // Events on now, soonest started first: listed under Calendar (and a voice one under its channel).
  // (As their current occurrence: its own name, if it has one.)
  const liveEvents = guildEvents.events.filter((e) => e.status === 'active').sort((a, b) => a.start_time - b.start_time || a.id - b.id)
    .map((e) => occurrenceView(e));
  const speaking = new Set(voice.status === 'connected' ? voice.speaking : []);

  function toggleCategory(id) {
    setCollapsed((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      try {
        localStorage.setItem(COLLAPSED_KEY, JSON.stringify([...next]));
      } catch {
        // Storage unavailable: it just won't be remembered.
      }
      return next;
    });
  }

  function openDialog(next) {
    setMenuOpen(false);
    setDialog(next);
  }

  const closeDialog = () => setDialog(null);

  function openEvents(eventId = null) {
    setEventsView(freshEventsView());
    openDialog({ type: 'events', eventId });
  }

  // A voice channel joins on click (desktop). On mobile a tap only opens it, and it's joined
  // from there: a stray tap shouldn't put you on a call.
  function openChannel(channel) {
    if (channel.type === 'voice' && !isMobile && voiceEnabled && has(channel.my_permissions, PERMISSIONS.CONNECT)) {
      joinVoice(guild.id, channel.id);
    }
    showContent();
  }

  // A joined thread, indented under its channel; on a computer it opens in full view, as in
  // Discord (on a phone a thread always covers its channel).
  function renderThread(thread) {
    const active = String(thread.id) === openThreadId && String(thread.parent_id) === channelId;
    const unread = unreadChannels.has(thread.id) && !(active && inFront);
    const mentions = active && inFront ? 0 : channelMentions.get(thread.id) ?? 0;
    return (
      <li key={`thread-${thread.id}`} className={`guild-thread${active ? ' active' : ''}${unread ? ' unread' : ''}`}>
        <Link
          to={`/guild/${guild.id}/${thread.parent_id}?thread=${thread.id}${isMobile ? '' : '&full=1'}`}
          replace={isMobile}
          onClick={showContent}
          className="guild-channel-link guild-thread-link"
          aria-current={active ? 'page' : undefined}
        >
          <span className="guild-thread-branch" aria-hidden="true" />
          <span className="guild-channel-name">{thread.name}</span>
          {mentions > 0 && ' '}
          {mentions > 0 && (
            <span className="mention-badge" aria-label={t('guilds.sidebar.mentionCount', { count: mentions })}>{mentions > 99 ? '99+' : mentions}</span>
          )}
        </Link>
      </li>
    );
  }

  function renderChannel(channel) {
    const active = String(channel.id) === channelId;
    // A voice channel's messages are only seen while its chat is open, and any only while the
    // app is in front.
    const reading = active && inFront && (channel.type !== 'voice' || voiceChatOpen);
    const unread = unreadChannels.has(channel.id) && !reading;
    const mentions = reading ? 0 : channelMentions.get(channel.id) ?? 0;
    const connected = channel.id === inVoice;
    // Muted itself or with its category (only its own mute gets the bell; the category has one).
    const muted = guildList.isMuted(channel.id);
    const ownMute = Boolean(guildList.mutes[channel.id]);
    const moving = dragged('channel', channel.id);
    // Someone being dragged here from another voice channel (useVoiceMemberDrag).
    const dropTarget = memberDrag?.overChannelId === channel.id && memberDrag.channelId !== channel.id;
    const voiceDrop = channel.type === 'voice' ? channel.id : undefined;
    return (
      <React.Fragment key={channel.id}>
      <li
        className={`guild-channel${active ? ' active' : ''}${unread ? ' unread' : ''}${muted ? ' muted' : ''}${connected ? ' connected' : ''}${dropTarget ? ' voice-drop-target' : ''}${moving.className}`}
        style={moving.style}
        data-voice-drop={voiceDrop}
        data-drag-row="channel"
        data-id={channel.id}
        data-category={channel.category_id ?? ''}
        {...dragProps('channel', channel.id)}
      >
        <Link
          draggable={false}
          to={`/guild/${guild.id}/${channel.id}`}
          replace={isMobile}
          onClick={() => openChannel(channel)}
          className="guild-channel-link"
          aria-current={active ? 'page' : undefined}
        >
          <ChannelIcon channel={channel} className="guild-channel-icon" />
          <span className="guild-channel-name">{channel.name}</span>
          {channel.type === 'voice' && channel.user_limit > 0 && (
            // How many are in it of how many can be, as in Discord.
            <span
              className={`guild-channel-limit${(channel.voice?.length ?? 0) >= channel.user_limit ? ' full' : ''}`}
              title={t('guilds.sidebar.userLimit', { count: channel.user_limit })}
            >
              {String(channel.voice?.length ?? 0).padStart(2, '0')}/{String(channel.user_limit).padStart(2, '0')}
            </span>
          )}
          {ownMute && <Icon icon={faBellSlash} className="guild-channel-muted" title={t('guilds.sidebar.muted')} aria-label={t('guilds.sidebar.muted')} />}
          {mentions > 0 && ' '}
          {mentions > 0 && (
            <span className="mention-badge" aria-label={t('guilds.sidebar.mentionCount', { count: mentions })}>{mentions > 99 ? '99+' : mentions}</span>
          )}
        </Link>
        {!isMobile && channel.type === 'voice' && (
          // Opens the chat without joining (clicking the channel joins).
          <Link
            draggable={false}
            to={`/guild/${guild.id}/${channel.id}?chat=1`}
            onClick={showContent}
            className={`guild-sidebar-icon-button guild-channel-chat-button${unread || mentions > 0 ? ' unread' : ''}`}
            aria-label={t('guilds.sidebar.openChatNamed', { name: channel.name })}
            title={t('guilds.sidebar.openChat')}
          >
            <Icon icon={faMessage} />
          </Link>
        )}
        {!isMobile && (managesChannels || (['text', 'voice'].includes(channel.type) && has(channel.my_permissions, PERMISSIONS.MANAGE_WEBHOOKS))) && (
          <button
            type="button"
            className="guild-sidebar-icon-button"
            aria-label={t('guilds.sidebar.editChannelNamed', { name: channel.name })}
            title={t('guilds.sidebar.editChannel')}
            onClick={() => openDialog({ type: 'channel', channel })}
          >
            <Icon icon={faGear} />
          </button>
        )}
      </li>
      {channel.watch_party && (
        <li className="guild-channel-watch" title={channel.watch_party.title ?? undefined}>
          <Icon icon={faClapperboard} className="guild-channel-watch-icon" aria-hidden="true" />
          <span className="guild-channel-watch-title">
            {channel.watch_party.playing
              ? t('voice.watchParty.sidebarPlaying', { title: channel.watch_party.title ?? t('voice.watchParty.untitled') })
              : t('voice.watchParty.sidebarPaused', { title: channel.watch_party.title ?? t('voice.watchParty.untitled') })}
          </span>
        </li>
      )}
      {liveEvents.filter((e) => e.channel_id === channel.id).map((event) => (
        <li key={`event-${event.id}`} className="guild-channel-event">
          <button type="button" className="guild-channel-event-link" onClick={() => openEvents(event.id)}>
            <Icon icon={faCalendarDays} className="guild-channel-event-icon" aria-hidden="true" />
            <span className="guild-channel-event-name">{t('guilds.sidebar.liveEvent', { name: event.name })}</span>
          </button>
        </li>
      ))}
      {channel.voice?.length > 0 && (
        <li className={`guild-channel-voice${dropTarget ? ' voice-drop-target' : ''}`} data-voice-drop={voiceDrop}>
          <VoiceChannelMembers
            members={channel.voice}
            speaking={channel.id === inVoice ? speaking : new Set()}
            inChannel={channel.id === inVoice}
            dragProps={(userId, name) => memberDragProps(userId, name, channel.id)}
            draggingId={memberDrag?.userId ?? null}
          />
        </li>
      )}
      {threadsOf(channel).map(renderThread)}
      </React.Fragment>
    );
  }

  return (
    <div id="guild-sidebar" className="guild-sidebar">
      <div className="guild-header" ref={menuRef}>
        <button
          type="button"
          className="guild-header-button"
          aria-haspopup="menu"
          aria-expanded={menuOpen}
          onClick={() => setMenuOpen((open) => !open)}
        >
          <span className="guild-header-name">{guild.name}</span>
          <Icon icon={menuOpen ? faXmark : faChevronDown} />
        </button>

        {menuOpen && (
          <div className="guild-menu" role="menu">
            {can(PERMISSIONS.CREATE_INVITE) && (
              <button type="button" role="menuitem" className="guild-menu-item accent" onClick={() => openDialog({ type: 'invite' })}>
                {t('guilds.sidebar.invitePeople')} <Icon icon={faUserPlus} />
              </button>
            )}
            {opensSettings && (
              <button type="button" role="menuitem" className="guild-menu-item" onClick={() => openDialog({ type: 'settings' })}>
                {t('guilds.sidebar.guildSettings')} <Icon icon={faGear} />
              </button>
            )}
            {levelsOn(guild) && (
              <button type="button" role="menuitem" className="guild-menu-item" onClick={() => openDialog({ type: 'leaderboard' })}>
                {t('levels.leaderboard.title')} <Icon icon={faTrophy} />
              </button>
            )}
            {can(PERMISSIONS.VIEW_AUDIT_LOG) && (
              <button type="button" role="menuitem" className="guild-menu-item" onClick={() => openDialog({ type: 'audit' })}>
                {t('guilds.sidebar.auditLog')} <Icon icon={faClipboardList} />
              </button>
            )}
            {canCreateEvents(guild) && (
              <button type="button" role="menuitem" className="guild-menu-item" onClick={() => openDialog({ type: 'eventEditor' })}>
                {t('guilds.sidebar.createEvent')} <Icon icon={faCalendarPlus} />
              </button>
            )}
            {managesChannels && (
              <>
                <button type="button" role="menuitem" className="guild-menu-item" onClick={() => openDialog({ type: 'channel' })}>
                  {t('guilds.sidebar.createChannel')} <Icon icon={faPlus} />
                </button>
                <button type="button" role="menuitem" className="guild-menu-item" onClick={() => openDialog({ type: 'category' })}>
                  {t('guilds.sidebar.createCategory')} <Icon icon={faFolderPlus} />
                </button>
              </>
            )}
            <button type="button" role="menuitem" className="guild-menu-item" onClick={() => openDialog({ type: 'notifications' })}>
              {t('guilds.sidebar.notificationSettings')} <Icon icon={faBell} />
            </button>
            {!isOwner && (
              <>
                <div className="guild-menu-separator" />
                <button type="button" role="menuitem" className="guild-menu-item danger" onClick={() => openDialog({ type: 'leave' })}>
                  {t('guilds.sidebar.leaveGuild')} <Icon icon={faRightFromBracket} />
                </button>
              </>
            )}
          </div>
        )}
      </div>

      <nav
        className={`guild-channel-list${drag || memberDrag ? ' reordering' : ''}`}
        aria-label={t('guilds.sidebar.channels')}
        ref={listRef}
        // Right-click on the empty space (a row's own menu has already handled its clicks).
        onContextMenu={(e) => {
          if (e.defaultPrevented || !listMenuItems.length) return;
          if (e.target.closest('[data-drag-row], .guild-channel, .guild-channel-voice')) return;
          e.preventDefault();
          setRowMenu({ kind: 'list', anchor: { left: e.clientX, right: e.clientX, top: e.clientY, bottom: e.clientY } });
        }}
        {...listPress}
        onTouchStart={onListTouchStart}
      >
        {drag?.lineTop != null && <div className="channel-drop-line" style={{ top: drag.lineTop }} aria-hidden="true" />}
        {memberDrag && createPortal(
          // A copy of the person being moved, following the pointer.
          <div className="voice-member-ghost" style={{ left: memberDrag.x, top: memberDrag.y }} aria-hidden="true">
            <UserAvatar userId={memberDrag.userId} className="voice-member-avatar" />
            <span className="voice-member-name">{memberDrag.name}</span>
          </div>,
          document.body,
        )}
        <button type="button" className="guild-events-button" onClick={() => openEvents()}>
          <Icon icon={faCalendarDays} className="guild-channel-icon" aria-hidden="true" />
          <span className="guild-channel-name">
            {t('guilds.sidebar.calendar')}
          </span>
        </button>
        {liveEvents.length > 0 && (
          <ul className="guild-live-events" aria-label={t('guilds.sidebar.happeningNow')}>
            {liveEvents.map((event) => (
              <li key={event.id}>
                <button
                  type="button"
                  className="guild-live-event"
                  aria-label={t('guilds.sidebar.happeningNowEvent', { name: event.name })}
                  title={event.name}
                  style={eventColor(event) ? { '--event-color': eventColor(event) } : undefined}
                  onClick={() => openEvents(event.id)}
                >
                  <span className="guild-live-event-dot" aria-hidden="true" />
                  <span className="guild-live-event-name"><EventEmoji emoji={event.emoji} />{event.name}</span>
                </button>
              </li>
            ))}
          </ul>
        )}
        <ul>{uncategorized.map(renderChannel)}</ul>

        {categories.map((category) => {
          const isCollapsed = collapsed.has(category.id);
          // Collapsed, a category still shows the open channel, unread ones and your voice
          // channel (like Discord).
          const shown = isCollapsed
            ? category.channels.filter((c) => String(c.id) === channelId || unreadChannels.has(c.id) || channelMentions.has(c.id) || c.id === inVoice || hasUnreadThread(c))
            : category.channels;
          const moving = dragged('category', category.id);
          return (
            <div
              key={category.id}
              className={`guild-category${moving.className}`}
              style={moving.style}
              data-category-block=""
              data-id={category.id}
            >
              <div className={`guild-category-header${guildList.isCategoryMuted(category.id) ? ' muted' : ''}`} data-drag-row="category" data-id={category.id} {...dragProps('category', category.id)}>
                <button
                  type="button"
                  className="guild-category-toggle"
                  aria-expanded={!isCollapsed}
                  onClick={() => toggleCategory(category.id)}
                >
                  <Icon icon={isCollapsed ? faChevronRight : faChevronDown} className="guild-category-chevron" />
                  <span>{category.name}</span>
                  {guildList.isCategoryMuted(category.id) && (
                    <Icon icon={faBellSlash} className="guild-channel-muted" title={t('guilds.sidebar.muted')} aria-label={t('guilds.sidebar.muted')} />
                  )}
                </button>
                {managesChannels && !isMobile && (
                  <>
                    <button
                      type="button"
                      className="guild-sidebar-icon-button"
                      aria-label={t('guilds.sidebar.editCategoryNamed', { name: category.name })}
                      title={t('guilds.sidebar.editCategory')}
                      onClick={() => openDialog({ type: 'category', category })}
                    >
                      <Icon icon={faGear} />
                    </button>
                    <button
                      type="button"
                      className="guild-sidebar-icon-button"
                      aria-label={t('guilds.sidebar.createChannelIn', { name: category.name })}
                      title={t('guilds.sidebar.createChannelShort')}
                      onClick={() => openDialog({ type: 'channel', categoryId: category.id })}
                    >
                      <Icon icon={faPlus} />
                    </button>
                  </>
                )}
              </div>
              <ul>{shown.map(renderChannel)}</ul>
            </div>
          );
        })}

        {uncategorized.length === 0 && categories.length === 0 && (
          <p className="guild-sidebar-empty">{t('guilds.sidebar.noChannels')}</p>
        )}
      </nav>

      {rowMenu?.kind === 'list' && listMenuItems.length > 0 && (
        <ContextMenu
          title={guild.name}
          label={guild.name}
          items={listMenuItems}
          anchor={rowMenu.anchor}
          sheet={isMobile}
          onClose={closeRowMenu}
        />
      )}
      {menuChannel && (
        <ChannelMenu
          guild={guild}
          channel={menuChannel}
          anchor={rowMenu.anchor}
          sheet={isMobile}
          onEdit={() => openDialog({ type: 'channel', channel: menuChannel })}
          onClone={() => openDialog({ type: 'clone', channel: menuChannel })}
          onDelete={() => openDialog({ type: 'deleteChannel', channel: menuChannel })}
          onClose={closeRowMenu}
        />
      )}
      {menuCategory && (
        <CategoryMenu
          guild={guild}
          category={menuCategory}
          channels={guild.channels.filter((c) => c.category_id === menuCategory.id)}
          collapsed={collapsed.has(menuCategory.id)}
          anchor={rowMenu.anchor}
          sheet={isMobile}
          onToggle={() => toggleCategory(menuCategory.id)}
          onEdit={() => openDialog({ type: 'category', category: menuCategory })}
          onCreateChannel={() => openDialog({ type: 'channel', categoryId: menuCategory.id })}
          onDelete={() => openDialog({ type: 'deleteCategory', category: menuCategory })}
          onClose={closeRowMenu}
        />
      )}
      {dialog?.type === 'events' && (
        <Suspense fallback={null}><EventsDialog
          guild={guild}
          user={user}
          events={guildEvents.events}
          loaded={guildEvents.loaded}
          setRsvp={guildEvents.setRsvp}
          history={eventHistory.history}
          loadHistory={eventHistory.loadRange}
          eventId={dialog.eventId ?? null}
          occurrence={dialog.occurrence ?? null}
          on={dialog.on ?? null}
          past={dialog.past ?? null}
          view={eventsView}
          onView={(changes) => setEventsView((view) => ({ ...view, ...changes }))}
          onOpenEvent={(id, occurrence = null, past = null) => setDialog({ type: 'events', eventId: id, occurrence, past })}
          onCreate={(start = null) => setDialog({ type: 'eventEditor', start, back: true })}
          onEdit={(event, scope, occurrence = null) => setDialog({ type: 'eventEditor', event, scope, occurrence, back: true })}
          onClose={closeDialog}
        /></Suspense>
      )}
      {dialog?.type === 'eventEditor' && (
        <Suspense fallback={null}><EventEditor
          guild={guild}
          event={dialog.event}
          scope={dialog.scope ?? 'all'}
          occurrence={dialog.occurrence ?? null}
          start={dialog.start ?? null}
          onSaved={(saved) => {
            guildEvents.upsert(saved);
            // Back to the date edited ("this event"), or the event (a new one after "this and following").
            setDialog({ type: 'events', eventId: saved.id, occurrence: dialog.scope === 'this' ? dialog.occurrence : null });
          }}
          onClose={() => (dialog.back ? setDialog({ type: 'events', eventId: dialog.event?.id ?? null, occurrence: dialog.occurrence ?? null }) : closeDialog())}
        /></Suspense>
      )}
      {dialog?.type === 'invite' && <InviteDialog guild={guild} onClose={closeDialog} />}
      {dialog?.type === 'audit' && <AuditLogDialog guild={guild} user={user} onClose={closeDialog} />}
      {dialog?.type === 'leaderboard' && <LeaderboardDialog guild={guild} user={user} onClose={closeDialog} />}
      {dialog?.type === 'notifications' && <NotificationDialog guild={guild} onClose={closeDialog} />}
      {dialog?.type === 'settings' && <Suspense fallback={null}><GuildSettingsDialog guild={guild} user={user} onClose={closeDialog} /></Suspense>}
      {dialog?.type === 'category' && <CategoryDialog guild={guild} user={user} category={dialog.category} onClose={closeDialog} />}
      {dialog?.type === 'channel' && (
        <ChannelDialog
          guild={guild}
          user={user}
          channel={dialog.channel}
          categoryId={dialog.categoryId}
          onCreated={(created) => navigate(`/guild/${guild.id}/${created.id}`)}
          onClose={closeDialog}
        />
      )}
      {dialog?.type === 'clone' && (
        <CloneChannelDialog
          guild={guild}
          channel={dialog.channel}
          onCreated={(created) => navigate(`/guild/${guild.id}/${created.id}`)}
          onClose={closeDialog}
        />
      )}
      {dialog?.type === 'deleteChannel' && (
        <ConfirmDialog
          title={t('guilds.sidebar.deleteChannel.title', { name: dialog.channel.name })}
          message={t(`guilds.sidebar.deleteChannel.${{ list: 'messageList', doc: 'messageDoc' }[dialog.channel.type] ?? 'messageText'}`, { name: dialog.channel.name })}
          confirmLabel={t('guilds.sidebar.deleteChannel.confirm')}
          focusConfirm
          onConfirm={async () => {
            await deleteChannel(guild.id, dialog.channel.id);
            if (String(dialog.channel.id) === channelId) navigate(`/guild/${guild.id}`, { replace: true });
          }}
          onClose={closeDialog}
        />
      )}
      {dialog?.type === 'deleteCategory' && (
        <ConfirmDialog
          title={t('guilds.sidebar.deleteCategory.title', { name: dialog.category.name })}
          message={t('guilds.sidebar.deleteCategory.message', { name: dialog.category.name })}
          confirmLabel={t('guilds.sidebar.deleteCategory.confirm')}
          focusConfirm
          onConfirm={() => deleteCategory(guild.id, dialog.category.id)}
          onClose={closeDialog}
        />
      )}
      {dialog?.type === 'leave' && (
        <ConfirmDialog
          title={t('guilds.sidebar.leave.title', { name: guild.name })}
          message={t('guilds.sidebar.leave.message', { name: guild.name })}
          confirmLabel={t('guilds.sidebar.leaveGuild')}
          onConfirm={async () => {
            await leaveGuild(guild.id);
            guildList.removeGuild(guild.id);
          }}
          onClose={closeDialog}
        />
      )}
    </div>
  );
}
