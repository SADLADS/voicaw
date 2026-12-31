# Realtime, online status and push notifications

## Realtime: WebSocket for push, REST for fetch/mutate

`server/index.js` exports the Express `app`; only when run directly (`require.main === module`)
does it bind `PORT` (default 3000) and attach the `ws` server (`sockets.js`
`attachWebSocketServer`) to the same HTTP server. `clients` and `sendToUserSockets` are
module-level in `sockets.js`, so routes can push events (and tests can fake sockets through
`app.locals.clients`). Clients
identify themselves post-connect with `{ type: 'identify', token }` (JWT), or, logged in by
the cookie, `{ type: 'identify', ticket }` (a one-time ticket from `POST /socket-ticket`; an
unknown one closes with 4001, see The login cookie in `docs/auth-and-encryption.md`); the server maps
`userId -> [sockets]` in an in-memory `clients` Map (a user can have multiple open sockets/tabs).
Limits (security audit, 2026-11-18): a message is at most 256 KB (`maxPayload`; the biggest the
app sends is `activity`, three pictures of 48 KB), a socket that hasn't identified within 15 s is
closed (1008 "Not identified"), and one address (nginx's `X-Forwarded-For`) may hold 20 sockets
that haven't identified yet (`socketLimits.js`, shared with bots' gateway, whose messages are at
most 8 KB).
Server -> client push events: `new_dm`, `delete_dm`, `edit_dm`, `reaction_add`, `reaction_remove`,
`dm_pin` (see Pinned messages), `dm_link_previews` (and groups' `group_dm_message_link_previews`:
a sender's encrypted link previews; see Link previews),
`user_status` and `presence_snapshot` (see Online status), `user_profile` (someone changed their
profile, to every logged-in socket; see Profiles), `account_deleted` (to your own sockets: log
out; see Deleting an account), `session_revoked` (to the sockets of a session logged out from
another device: log out; see Login sessions), `message_sound` (play the Message sound; see Sounds), and for guilds (see Guilds) `guild_add`, `guild_update`, `guild_remove`,
`guild_member_add`, `guild_member_remove`, `guild_message_new` / `_edit` / `_embeds` (link previews, or Remove Previews' flags) / `_delete` / `_pin` (a
webhook's edit also carries `embeds`, `attachments`, `flags`),
`guild_reaction_add` / `_remove` (the removal with who and which emoji, for bots), `guild_member_update` (roles), `guild_emojis_update`,
`guild_order` (your guild rail order, to your other devices), `guild_channel_mute` (you muted or
unmuted a channel, to your other devices; see Mentions), `guild_mute` (the same for a whole
guild), `guild_category_mute` (the same for a category), `guild_channel_notify` (you set a
channel's notification level, to your other devices), `conversation_settings` (you pinned or
muted a DM or group, to your other devices; see `docs/client.md`), `preferences` (you changed
an account preference, to your other devices; see `docs/client.md`), `friends` (your friends
or friend requests changed, to both people's devices with each one's lists; see Friends in
`docs/client.md`), `dictionary` (your
encrypted spellcheck dictionary was saved, to your devices; see `docs/auth-and-encryption.md`),
`emoji_usage` (your encrypted emoji usage was saved, to your devices; see Emoji usage in
`docs/auth-and-encryption.md`),
`guild_voice_state` (someone
joined, left or (un)muted in a voice channel), `guild_watch_party` (a voice channel's Watch
Together changed or ended, with the activity log's new entry, to whoever can see it; see Voice channels in `docs/voice-and-calls.md`), `guild_thread_update` / `_delete` (to whoever can
see the thread's channel) and `guild_thread_member` (you joined or left a thread, to your devices;
see Threads in `docs/guilds.md`), `guild_mention` (only to whoever a new message
mentions, for their red counts), `guild_task_upsert` / `_delete` / `guild_tasks_move` /
`guild_task_comment_new` / `_edit` / `_delete` (to whoever can see the list channel) and
`guild_task_assigned` (only to whoever was just assigned; see List channels),
`guild_event_create` / `_update` / `_delete` (an event, to whoever can see it; one moved out of
sight is a delete for those who lose it) and `guild_event_interest` (someone's RSVP changed,
with the new counts and waitlist; see RSVPs in `docs/guilds.md`),
`guild_document_upsert` (a feed card) / `_update` (the whole document, after a save) / `_delete` /
`guild_document_reaction_add` / `_remove` (to whoever can see the document channel), for calls `call_incoming`, `call_update`,
`call_end`, and for group DMs `group_dm_add` / `_update` / `_remove` / `_epoch` /
`_message_new` / `_message_edit` / `_message_delete` / `_message_pin` / `_reaction_add` / `_reaction_remove`, and `typing`
(see Typing indicator). A 30s heartbeat
(ping/pong) prunes dead connections.

Client side, `client/src/utils/ws-client.js` wraps this with `connectWebSocket`/`closeWebSocket`
and a pub/sub listener API (`onNewDm`, `onDeleteDm`, `onEditDm`, `onReactionAdd`, `onReactionRemove`, `onDmPin`, `onGuildEvent`,
`onCallEvent`, `onGroupEvent`), auto-reconnecting
every 3s on close. Events sent while a socket was closed are lost, so open chats catch up by
fetching instead (Catching up in `docs/messages.md`), and back online `useGuildList` fetches the
guild list and every guild layout opened so far again (layouts are otherwise only patched by
events: a phone's app back from the background showed people in voice channels they had left
until restarted). Browsers can't see the heartbeat's pings, and a phone back from sleep or on
another network can keep a socket that looks open but is dead for minutes, so coming back on
screen or online the client sends `{ type: 'ping' }`; no `pong` within 5 s and it drops that
socket and connects again (`checkConnection`; only once the server has answered the ping sent on
opening, so an older server isn't reconnected to every time). All non-realtime DM operations (fetch history, send, mark read) go through the
plain REST API in `client/src/services/dmService.js` / `client/src/utils/api.js` instead.

Bots connect to `/api/gateway` instead (the same HTTP server; `attachWebSocketServer` sends
upgrades there to `gateway.js`): Discord's gateway protocol, where each session sits in `clients`
as one of the bot's sockets and turns these events into Discord's (see `docs/bots.md`).

## Typing indicator

"Alice is typing…" (bold names, three bouncing dots) just above the message box in DMs, group
DMs, guild text channels and a document's replies; never in notes. Like Discord:
- Sending: `services/typingService.js` `noteTyping(chatId)`, called by `Composer` on every edit
  while the box has text, posts `POST /api/typing { chatId }` at most every 8s per chat.
  Sending the message or emptying the box (`typingDone`) resets that, so the next one tells the
  others at once. Turned off in Settings → Privacy ("Let others see when I'm typing",
  `utils/privacy.js` `sendTyping`, on by default), nothing is sent; you still see others.
- Server (`routes/typing.js`): checks you may write there (the other person exists for a DM;
  member of the group; View Channel and Send Messages in the channel, or the document's
  channel), then sends `typing { chatId, userId }` to everyone else who can see the chat, with
  `chatId` as *they* name it (for a DM, the typer's id). At most one a second per person and
  chat: sooner gets 429, and the client tries again a second later unless the message was sent
  or the box emptied by then. Nothing is stored.
- Showing: `utils/typing.js` keeps who is typing per chat (`useTyping(chatId)`); someone is
  forgotten 10s after their last event or when their message arrives (`ChatPane` clears the
  newest message's sender). `TypingIndicator` sits over room kept free at the bottom of the
  message list (`--vc-typing-height`), so it coming and going moves nothing; the dots stand
  still with reduced motion.
- Privacy: in DMs and group DMs this tells the server when you're typing and to whom (it
  already sees when messages are sent), never what. Hence the Privacy setting.

## Online status

Four states: `online` (active on a computer), `mobile` (active only on a phone or tablet),
`idle` (connected, nothing active) and `offline` (no sockets). The server works it out from all
of a user's sockets (`sockets.js` `statusOf`): any active computer wins, then any active phone.
- Each socket's `presence` message (sent before `identify`, on focus/visibility/chat changes and
  every 15s) carries `mobile` (the device, `isMobileDevice()` in `utils/presence.js`, not the
  chosen layout) and `idleIn`: ms until that device counts as idle (10 min after its last input
  in the app: pointer, keys, wheel, focus; a phone's is 0 as soon as the app is hidden). The server
  turns that into `activeUntil` (capped at 10 min); a 15s sweep catches it passing. Input after
  going idle sends presence at once.
- Only changes are broadcast (`user_status { userId, status }`, to every logged-in socket).
  Losing the last socket starts a 15s grace period before `offline`, so reloads, blips and API
  restarts don't flicker. Going offline saves `users.last_online` (unix s) and puts it in the
  event (`lastOnline`); it's also saved for everyone online once a minute, so a crash loses at
  most that. NULL means never seen since this was added.
- Each identify gets `presence_snapshot { statuses: { id: status } }` (everyone not offline), so a
  device that was disconnected catches up. `/dms-list`, guild members and a group DM's `users`
  also carry `status` and `last_online`.
- Client: `utils/presence.js` is the store (snapshot + changes; before the first snapshot, a
  user's own `status` from the API), `hooks/usePresence.js` returns `presenceOf(user)` →
  `{ status, lastOnline }`. `StatusIcon` draws it the same everywhere (DM list, the DM header's picture before the name, member lists, group members, profile card) (STATUS ICONS in
  `voicaw.css`): on the bottom right corner of the picture, a diamond coloured by status, a phone
  for `mobile`. Picture and icon go in a `.status-avatar`, which cuts the icon's shape (plus a
  gap) out of the picture with a CSS mask, so it works on any background; sizes are CSS
  variables per place. Beside its picture, the DM header adds only "Last seen …" (when offline; the icon says the rest);
  the profile card shows the status or "Last seen …". Idle and mobile members count as online in
  the member list.

## Activities (Rich Presence)

What people are doing, as Discord's activities: "Playing Hades" from their games (the desktop
app's Rich Presence, see Rich Presence in `docs/desktop-and-site.md`), and bots' own ("Watching 3
guilds", a custom status; gateway Presence Update). Built 2026-10-09.
- Server (`activities.js`): kept on the socket that set them, in memory only, gone when it
  closes (only games' names and times are saved, below). A socket sends `activity { activities }` (cleaned: at most 3,
  128-character texts, people's types 0/2/3/5, bots' 0-5; 20 a minute per account, all its
  sockets together, since each set goes to everyone; clearing them always goes through) once it's identified;
  someone's activities are their most recently set socket's (an invisible bot's don't show).
  Changes go to every logged-in socket as `user_activities { userId, activities }`, and
  `presence_snapshot` carries `activities: { id: [...] }`. One activity: `{ name, type, details,
  state, start, end, partySize, partyMax, imageText, image, smallIcon, smallText, statusShows }`: `name` null
  for a game the app couldn't name, start/end unix ms, `image` a picture's id, `smallIcon`
  'playing' | 'paused' | null (a music player's state: a play or pause badge on the picture's
  corner on the card) with its hover text, `statusShows` 'state' | 'details' | null (the text the
  short line under names uses instead of the name; bots see it as `status_display_type`).
- Pictures: the app sends a game's picture (JPEG or PNG, at most 48 KB; the app makes them 128
  px) as base64 in the activity the first time on each connection, then only its id; the server
  keeps the last 500 in memory (at most 12 per account, its newest, so one account can't push
  out everyone else's) by the SHA-256 of their bytes and serves them at
  `GET /api/activity-images/<id>` (no login: `<img>` can't send one, and the hash says nothing
  about who plays it; cached a day).
- Client: `utils/activities.js` is the store (snapshot + changes) and the wording, `hooks/
  useActivities.js` subscribes. `ws-client.js` `setOwnActivities` (from `useDesktopApp`) sends this
  device's, at most one every 5 s (the latest), and again after each reconnect. Shown in
  `ActivityLine` ("Playing **Hades**", the first one: the desktop app puts games before music
  and videos, then the latest started, after its kind's icon: gamepad Playing,
  note Listening, TV Watching, broadcast tower Streaming, trophy Competing, none for a custom
  status; under names in the guild member list, and
  in the DM list and Friends where there's no custom status, as Discord) and `Activities` (the
  profile card: per activity a heading, the picture or that icon, name, details, state with
  "(2 of 4)", "12:34 elapsed" / "3:00 left", ticking).
- **Streaming in guild voice** (built 2026-10-09, as Discord's Go Live): someone sharing their
  screen in a guild voice channel shows "Streaming in **lounge**" (broadcast tower, in the live
  red) in `ActivityLine`, before any game, and a Streaming section first on their card (channel,
  guild, Go to channel). Not an activity: nothing more is broadcast. `utils/voiceStreams.js` keeps
  it from what the app already gets about voice channels it can see: the guild list's `streams`
  (`[{ user_id, channel_id, channel_name }]`, from `voice.js` `guildVoiceFor`), guild layouts
  (`self_stream` in each voice channel's `voice`) and `guild_voice_state` events (which carry
  `channelName`), fed by `useGuildList`. So the server's channel visibility decides who learns
  it, and a private channel's stream stays private. Never for DM or group calls (private and
  end-to-end encrypted). Checked in `e2e/voicestream.mjs`.
- Bots get people's in PRESENCE_UPDATE (`activities`, Discord's shape, no application id or
  pictures) with the presences intent, and when they change.

### Activity history

Built 2026-10-13, for the full profile's Activity tab (Full profiles in `docs/client.md`).
`activityHistory.js` turns people's activities, as they change (`refreshActivities` calls
`record`), into play sessions in `activity_sessions (user_id, name, started_at, ended_at)`, unix s:
only "Playing" activities with a name, never bots', never the rest of what the game says. A game
that stops and starts again within 5 minutes carries on its last session. Open sessions' ends
move on every minute (`tick`), so a restart loses at most that; rows over 30 days old are deleted
hourly (`prune`). Changes for one person run in order (a promise per person). With
`showActivity` off nothing is recorded, and turning it off deletes their rows (`forget`, from
`PUT /preferences`); deleting the account deletes them too. At most 20 new sessions an hour per
person (a script making up game names can't add rows by the thousand). `historyOf(id)` sums them per game
(`{ name, seconds, lastPlayed, sessions, playing }`, last played first, at most 50 games).

## Push notifications (Web Push)

Web push (`web-push` + VAPID) is the **only** source of OS notifications; the page itself never
shows a `Notification`. Subscriptions live per device in `push_subscriptions` (an endpoint belongs to
one user at a time).
- Client (`services/pushService.js`): `getPushStatus()` covers each platform. On iOS/iPadOS, web push
  only works from the Home Screen app. `enableNotifications()` must be called directly from a tap
  (`requestPermission()` first, or iOS drops the gesture). It's used by `NotificationPrompt` (banner
  in the DM view) and `NotificationSettings` (Settings). `Layout` re-syncs the subscription on every
  start via `ensureSubscription()` when permission is granted and the user hasn't turned it off
  (`localStorage.pushDisabled`). Logout calls `disableNotificationsOnThisDevice()` *before* the token
  is cleared, so the server forgets the device.
- A notification's click (`service-worker.js`, `pushNotifications.js` `notificationTarget`)
  opens the push's `url` only if it's one of the app's own pages; anything else (another site,
  which a server, or an "other server" someone chose, could name) opens the app's start instead
  (2026-11-20, security audit; the Android app already only takes app routes).
- Server: `sendPushToUser()` (drops 404/410 subscriptions). Each request to a push service has a
  10 s timeout. An account keeps at most 20 subscriptions (the oldest go), web push endpoints
  must be https addresses (also when the service worker swaps one in), and saving (60 an hour)
  and `/test-push` (5 a minute) are rate limited (security audit, 2026-11-18). New DMs are pushed unless the
  recipient muted the conversation (`isConversationMuted`) or `isViewingConversation()` says
  they're looking at that chat (group DMs: chat id
  `group-<id>`; guild channels: `channel-<id>`, and which guild messages push is in Mentions). That uses `presence`
  websocket messages (`{visible, chatId, sideChatId}`; `sideChatId` is a thread open beside its
  channel, `setSideChat`) that `ws-client` sends on focus/visibility/chat changes
  and every 15s. The server ignores presence older than 35s.
- Previews stay end-to-end encrypted. The DM push carries the ciphertext (never a private key)
  when it fits in a push (~4KB; 2450 characters, 2800 before the keys came along), plus
  `senderId`/`recipientId` and the sender's public keys as the server publishes them
  (`senderKeys`: identity key, encryption key, its signature; ~330 characters). `service-worker.js`
  → `services/pushNotifications.js` decrypts it on the device with the user's key (`keyStore`)
  and the sender's key checked exactly as opening the chat checks it (`dmSenderKey` →
  `contactKeys` `checkContactKeys`: signed by the identity key, pinned on first sight, never used
  when the identity differs from the pinned one), so a device that has never opened the chat
  shows the text too (2026-11-19; before, only devices that had: a phone whose browser cleared
  the app's storage, say, showed "New message" until each chat was opened again) without trusting the server more
  than opening the chat does. Only for the account logged in on the device; without
  `senderKeys`, or when they don't check out, the pinned key, which fails closed if it isn't the
  sender's current one. It falls back to "New message" when the message is too big, previews are off
  (`settingsStore`, IndexedDB, readable by the SW), the sender's keys don't check out, or the
  device is logged out. Previews off (Settings → Privacy, "Show message text in
  notifications") also swaps guild messages' and bot DMs' text, which the server sends
  readable, for "New message" (`notificationFromPush`, so the desktop and Android apps too). Group DM pushes do the same with the group keys saved on
  the device, for the group's name too (see Group names in `docs/group-dms.md`). Notifications are
  tagged per conversation.
- `pushsubscriptionchange` posts to the unauthenticated `/api/update-subscription`, keyed by the
  old endpoint and the device's secret (`services/pushSecret.js`: random, made by the device,
  kept in `settingsStore` for the SW and forgotten at logout; sent with `/save-subscription`, only
  its SHA-256 stored), since the endpoint alone is known to whoever used that browser before.
  Only a browser's subscription (endpoint and keys, never an app's `fcm`) on the same push
  service's host; a device without a secret (apps before 2026-11-19) can't swap and re-saves
  when next opened. Endpoints must be https on port 443, not a private address, and every web
  push connects through an agent with safeFetch's public-only lookup (`push.js` `pushAgent`), so
  a saved endpoint can't reach this host or its network. `/api/test-push` sends a test
  notification to all of the caller's devices.
- The desktop app has no web push: `sendPushToUser` also sends the payload to the user's sockets
  whose presence says `desktopNotifications` (the app, notifications on) as `notification
  { payload }`, so the same checks apply (viewing, levels, previews). See Desktop app.
- The Android app has no web push either: its subscription is a Firebase token (`fcm:<token>`
  endpoint, with the phone's own key), and `sendPushToUser` sends it the same payload through
  FCM, encrypted for that phone (`fcm.js`). Calls also get `call_stop` there
  (`sendToAndroidApps`) to stop the phone ringing. See Android app in `docs/desktop-and-site.md`.
- **Call notifications in browsers** (2026-12-04): a ringing call's push (`ringing`, `callId`)
  gets Answer and Decline buttons where the browser has them (Chrome and Edge, Android's Chrome
  too; not Safari or Firefox) and a ring-like vibration (`RING_VIBRATION`, phones that let a
  page vibrate: Android's Chrome) (`pushNotifications.js`). The service worker hands a button
  to an open page (`{ action: 'call' }`; Decline leaves the page where it is); with none open
  it saves it (`services/callNotificationActions.js`, IndexedDB, good for 75 s, read once) and
  opens the chat, and the page does it once logged in (`hooks/useNotificationCallActions.js`,
  `callClient.js` `answerWhenRinging` / `declineWhenRinging`). Not in the page's address, so no
  link can answer a call for someone. When the call stops ringing without being missed
  (answered or declined on any device, `calls.js` `stopRinging`), the callee's open pages and
  desktop apps get `notification_clear` for `call-<id>` and close it; a browser with no page
  open keeps it until it's dismissed (a push that shows nothing isn't allowed), and a missed
  call's push replaces it. What a web page can't do (2026-12-04): choose a notification's
  sound (the browser's own plays, once), ring on repeat or full screen; on an iPhone (Home
  Screen app) not even buttons or vibration. Ringing like a phone call needs the Android app.
- **Read on another device** (2026-12-16): the read routes also tell all the reader's sockets,
  so the unread dots, counts, mention badges, the desktop app's badge and the favicon dot go on
  their other devices without a reload: `dm_read { userId }` (`/dm-mark-read`, Layout drops that
  DM from `unreadDms`), `group_dm_read { groupId, allRead }` (useGroupList) and
  `guild_channel_read { guildId, channelId, allRead }` (useGuildList drops the channel's unread
  row, mentions included); bot DMs already had `bot_dm_read`. Read only up to an older message
  (`allRead: false`), the device fetches its counts again instead. `e2e/readsync.mjs` checks it.
- **When a chat is read** (`client/src/utils/inFront.js`, `hooks/useInFront.js`, 2026-12-31): only
  while the app is in front (page visible and window focused). The chat hooks mark read through
  `useReadInFront`: at once in front, otherwise the latest read waits until the window is back
  (dropped if the chat is left first; a failed one is retried every 5 s, six tries in all). Until
  then the open chat counts as unread like any other: `Layout` passes the unread lists no active
  chat while not in front, and the sidebars show its dot and badge. Before, a chat left open on
  an unfocused computer was read as each message came, which cleared it on every device.
- **Phones while you're at a computer** (`server/phonePushes.js`, 2026-12-31): while someone is using
  a computer that can notify them, `sendPushToUser` leaves their phones out (the Android app, and
  browsers saved with `mobile: true` by `/save-subscription`) and holds the newest push per tag in
  memory. Each presence says how long ago the device had input (`awayMs`: input in the page, or in
  the desktop app anywhere on the computer, `getIdle` in its bridge; a locked computer says a day).
  A computer counts for `phonePushMinutes` after that (account preference, 1 to 10, default 5;
  Settings → Notifications → Notifications on your phone), and only if it's the desktop app with notifications on
  or a browser whose login has a push subscription; otherwise phones are sent to at once. The
  status sweep (`releaseHeld`, every 15 s) sends what's held after two checks in a row with no
  computer in use (left, locked, closed): chats only if still unread (`readTags.js`), anything else
  only if it came after the last input. Calls and the test notification are never held. A restart
  forgets what's held (the chats are still unread in the app). Apps from before don't send
  `awayMs`, so they never hold a phone's pushes back. The online status isn't affected: it keeps to
  `idleIn`.
- **Clearing read chats** (`clearNotifications` in `push.js`): reading a chat anywhere takes its
  notification down on the reader's other devices. The four read routes (`/dm-mark-read`,
  `/group-dms/:id/read`, `/channels/:id/read`, `/bot-dms/:id/read`) call it once nothing is left
  unread there (reading up to an older message leaves a newer one's notification up). It only
  sends when a message push with that tag (`dm-<sender>`, `group-<id>`, `channel-<id>`,
  `bot-dm-<id>`) went out since the last clear, remembered in the database (`push_shown_tags`,
  since 2026-12-16; it was in memory, so a restart left earlier notifications up for good), so
  reading a busy channel doesn't send one per message. It sends `notification_clear { tags }` to the user's sockets (`ws-client` →
  `pushService.closeNotifications`: the service worker's notifications with that tag and the
  desktop app's) and to Android apps (`sendToAndroidApps`, normal FCM priority so a dozing
  phone isn't woken, kept for a day), which cancel it even while closed. A browser that isn't
  open can't be reached (web push must show something for every push), so a page also closes
  its own notifications for whichever chat it puts on screen (`setActiveChat` / `setSideChat`),
  and, when it connects and each time it comes to the front, the ones for chats read elsewhere
  meanwhile (`pushService.closeReadNotifications`, 2026-12-16): it lists its browser's chat
  notifications and asks `POST /notifications/read { tags }` (at most 50), which answers the
  ones with nothing unread (a channel they can't see counts as read) and sends a clear for any
  still noted as shown, so the user's apps drop them too. Calls, reactions and friend requests
  have their own clearing and are never in the answer.
  Reaction notifications (tagged per message) go when their chat is on one of the user's
  screens instead, since a reaction doesn't make a chat unread: `reactionPushes.js` notes each
  one that reached a device under its chat as presence names it (`noteReactionShown`: the
  reactor's id for a DM, `group-<id>`, `channel-<id>`), and a socket whose presence is visible
  with that `chatId` or `sideChatId` (on each presence, and when it identifies, since a loading
  page's presence comes first) clears them all in one `notification_clear`
  (`clearChatReactions`). The chat being open is enough, even with the message scrolled away.
- **Reaction notifications** (`reactionPushes.js`, as Discord's): a `reaction` push to a message's
  author when someone else reacts, never for poll votes or added answers, a reactor they
  blocked, a conversation they're looking at or have muted (in guilds: their level for the
  channel, its thread's channel or the guild being Nothing, or the channel or guild muted; the default
  Mentions counts, since the reaction is to them), and only as their account preference
  `reactionNotifications` allows (Settings → Notifications: `all` by default, `dms`, `off`).
  At most one per message and reactor in 30 s; each replaces the last for that message (`tag`
  `reaction-<chat>-<message id>`); no sound, and taking the reaction back leaves it.
  - Guilds (`chat: 'guild'`): the server sees the emoji, leaves votes out (`addReaction`'s
    `forPoll`, so bots' reactions too) and sends `emoji`, the message's `preview` and a worded
    `body` to every device, browsers included.
  - DMs and group DMs (`chat: 'dm'` / `'group'`): the server can't tell a vote from an emoji (on
    purpose, see Polls), and a browser must show a notification for every push, so these go
    only to apps that can drop one unshown (`sendToReactionApps`): desktop apps whose presence
    says `reactionPushes`, Android apps whose subscription does (`fcm.reactionPushes`; older
    apps say neither and get none). The push carries the encrypted reaction (`reaction`) and,
    when it fits, the message (`ciphertext`), with the ids they're bound to (`messageId`,
    `reactorId`, `senderId` = the author, `recipientId` / `groupId`, `epoch`, `replyTo`,
    `edited`). `notificationFromPush` opens them with the keys the device keeps (the reactor's
    pinned key; the group's saved keys, the reaction only if signed by its reactor) and returns
    null, i.e. nothing shown, for a vote, an added answer or anything that won't open. Browsers
    therefore never hear about reactions in encrypted chats.
- **"Pinned" and "poll ended" notifications** (`systemPushes.js`): those two system rows are
  messages in the chat, so they're pushed as the chat's own type (`dm`, `group`, `guild`:
  tagged, cleared and sounding like a message) with `system` = 'pin' / 'poll_end', `actorName`
  (the pinner or the poll's author) and, for polls, `mine` (to the author). A pin goes to
  everyone else in a DM or group (not in notes), and in a guild channel to the pinned message's
  author (as if mentioned) and whoever gets every message there (`mentions.js`
  `pushRecipients`). A closed poll goes to its author and its voters (in DMs and groups, anyone
  who reacted to it: the server can't tell votes from emoji), in a guild also whoever gets every
  message. Never about a chat being looked at or muted, nor from someone blocked. Both are true
  as worded without the message, so they reach browsers too; `notificationFromPush` words them
  ("Pinned a message: <text>", "Ann's poll “Q” has closed", "Your poll ... "). Guilds send the
  text as `preview`; DMs and groups send the pinned message or poll encrypted as
  `messageCiphertext` (not `ciphertext`, which apps from before would show as a new message)
  with `messageId`, `messageSenderId` (and `messageRecipientId` / `epoch`, `replyTo`, `edited`),
  opened with the keys the device keeps (a group's only if signed by its sender). Settings →
  Privacy's message text setting leaves the text out.
- **Friend request notifications** (`friendPushes.js`, called by `routes/friends.js`, built
  2026-10-27): `type: 'friend'` to every device, browsers included. `kind: 'request'` goes to the
  person asked (opens `/dm/friends`, the Pending tab), `kind: 'accepted'` to the asker when the
  other accepts (opens their DM). Payload: `name` (the sender's display name), `title`/`body`
  for apps that don't word it, `image`, `tag` `friend-<sender id>` (one per person, each replacing
  the last). `notificationFromPush` words the body on the device (`app.push.friendRequest` /
  `friendAccepted`). At most one per pair and kind in 5 min (asking, cancelling and asking again
  doesn't buzz each time); no sound; blocking either way already stops requests. When the request
  is answered (accepted, declined, cancelled, or ended by a block, `routes/blocks.js`) its
  notification is taken down on the asked person's devices: `clearNotifications` with its tag,
  noted as shown like a message push's (`noteShown`).
- **Admin alerts** (`adminAlerts.js`): a new report, sign-up request or Android tester request
  pushes `type: 'admin'` to every global admin (see Admin alerts in `docs/client.md`).
- Message pushes (`dm`, `group`, `guild`) also send `message_sound` to every socket of the user
  (see Sounds). Before showing one, the service worker asks the open pages
  (`handles-message-sound`, answered within 500 ms) whether one plays the Message sound itself;
  if so (or a focused window of the app doesn't answer) the notification is `silent`. On iPhones
  the page answers no even in front, so the notification sounds (iPhones and iPads under Sounds).
- The PWA manifest is `public/manifest.json` only (VitePWA `manifest: false`). The dev server also
  serves the real service worker (`devOptions`), so push works under `npm run dev`.
