# Guilds

## Guilds

Discord-style servers, always called **guilds** in the app and its code (never "servers": that
word is kept for the app's own server). **Not end-to-end encrypted**, on purpose: the server reads guild
messages, so it can do mentions, search and moderation. Encryption stays for DMs and (planned)
group DMs. Anyone can create a guild; its creator is the owner (`guilds.owner`).
- **Permissions** (`server/permissions.js`, copied in `client/src/utils/permissions.js`; a
  test checks they match) are Discord's model with a bit field: View Channel, Send Messages,
  Add Reactions, Manage Messages, Manage Channels, Manage Roles, Manage Guild, Create Invite,
  Kick, Ban, Administrator, Manage Emoji (and soundboard sounds), Connect, Speak, Use Soundboard, Video (`STREAM`: camera and screen sharing;
  voice), Mention Everyone (@everyone,
  @here and any role; not a default, guild-wide only), Pin Messages (not a default; split out of
  Manage Messages like Discord did, migration 3), Manage Webhooks (guild-wide only), View Audit
  Log (not a default, guild-wide only; see Audit log), Edit Tasks (list channels; see List
  channels), Create Documents (`CREATE_DOCUMENTS`, document channels; see Document channels), Create Threads and
  Send Messages in Threads (`CREATE_THREADS`, `SEND_MESSAGES_IN_THREADS`; see Threads), and for
  Watch Together in voice channels Queue Videos, Manage Queue (not a default) and Control
  Playback (`QUEUE_VIDEOS`, `MANAGE_QUEUE`, `CONTROL_PLAYBACK`; see Voice channels in
  `docs/voice-and-calls.md`), and Create Events (a default, migration 13) and Manage Events
  (`CREATE_EVENTS`, `MANAGE_EVENTS`; see Events), and Manage Levels (`MANAGE_LEVELS`, not a
  default, guild-wide only; see Levels). Every guild has an `@everyone`
  role (`is_everyone`, position 0, default: view, send, react, invite, connect, speak, edit tasks, video, create documents,
  create threads, send in threads, queue videos, control playback) plus orderable roles (`guild_roles`: name, colour
  0xRRGGBB or null, `hoist` = shown separately in the member list, `mentionable` = anyone may
  @mention it, position: higher ranks
  higher), given out in `guild_member_roles`. Guild permissions are @everyone's plus the
  member's roles'; the owner and Administrator get everything.
- **Channel overrides** (`guild_channel_overrides`, per role or member, `allow`/`deny` of the
  channel permissions: View, Send, React, Manage Messages, Pin Messages, Connect, Speak, Video,
  Queue Videos, Manage Queue, Control Playback, Edit Tasks, Create Documents, Create Threads, Send Messages in Threads; the editor shows a text, voice, list or document channel's) apply in order: @everyone's, the member's roles' (all denies, then
  all allows), the member's own. A **private channel** is @everyone denied View Channel. A
  channel you can't view doesn't exist for you: left out of your layout, 404, no events
  (`sendToChannel`), not in unread counts.
- **Category permissions** (2026-11-24, Discord's copy-and-sync model; `server/categoryOverrides.js`):
  a category has overrides of its own (`guild_category_overrides`, the same shape), edited in
  its dialog's Permissions tab (`CategoryDialog` → `ChannelPermissions` with `category`, every
  channel type's permissions) or made with "Private category" when creating it. They never count
  by themselves: a channel's permissions still come only from its own overrides, so every check
  stays as it was. Instead they're copied:
  - a new channel in a category starts with its overrides (a private one adds its own on top);
  - a change to a category's override goes, in the same transaction, to every channel of it that
    was **synced** (its overrides exactly the category's; worked out by comparing, nothing
    stored); channels changed by hand keep theirs. One `category_override_update` audit entry
    lists the channels that followed (`syncedChannels`);
  - a channel moved into another category (drag, `/move`, `/layout`, `PATCH` `categoryId`) that
    was synced with its old one (or had no category and no overrides) takes the new one's,
    silently, as in Discord (the user's choice), if the mover may make that change by hand
    (Manage Roles, only targets below them, only bits they have there); otherwise it moves and
    keeps its own, no longer synced. `lockPermissions` true always syncs, false never;
  - **Sync now** (`PUT /guilds/:id/channels/:c/sync`, Manage Roles, the same rules; audited as
    `channel_permissions_sync`) makes a channel its category's again. The channel's Permissions
    tab says "Synced with X" or "Not synced with X" with the button;
  - deleting a category keeps its channels' overrides.

  Routes: `GET /guilds/:id/categories/:c/overrides` and `PUT …/overrides/:targetType/:targetId`
  (`{ allow, deny }`, the channel route's rules with the actor's permissions in the category;
  answers `synced_channels`), `POST /guilds/:id/categories { name, private, roleIds }`. The
  layout gives each category `my_permissions` and `private` (from its own overrides) and each
  channel `permissions_synced`. A category is shown when you can see one of its channels, or
  else when you can view the category itself and it's empty or you manage channels, so a
  private category is hidden from those it's closed to.
- **Hierarchy:** you only manage roles, and kick, ban, change the roles of or set channel
  overrides for members, below your own highest role (yourself too; the owner is above all;
  `outranks`), only reorder roles below yours, and never give a permission (to a role or an
  override) you don't have yourself. Nor a role that holds one (security audit, 2026-11-19;
  stricter than Discord, which only looks at the order): a "Helper" with Manage Roles placed
  above a "Mods" role with Ban Members can't give Mods to anyone, only take it away.
- `server/guilds.js` has the member context (`getMember`: roles, `permissions`, `highest`),
  `getChannelAccess`, the per-member layout and the send helpers; `routes/guildRoles.js` the
  role, member-role and override routes. Guilds from before roles get their @everyone on start.
- Non-members get 404 for a guild, its channels and messages (it doesn't reveal what exists).
- A new guild gets a "Text Channels" category with `#general`. Channel names are normalised
  Discord style (lower case, spaces to `-`). Channels with no category sit above the
  categories; deleting a category keeps its channels, uncategorised. With Manage Channels,
  channels and categories are dragged into order in the channel list (`hooks/useChannelDrag.js`:
  a channel can go into another category or above them all, a line shows where; the layout
  changes at once, then saves): `PUT /guilds/:id/channels/:c/move { categoryId, beforeId }`
  (null `beforeId`: the end of that category) and `PUT /guilds/:id/categories/:c/move
  { beforeId }`. They only move the one item, so channels the mover can't see keep their places.
  `PUT /guilds/:id/layout` sets the whole order at once (every category id, every channel
  `{id, categoryId}`), so it only works for someone who sees every channel.
- `GET /guilds/:id` (and the `guild_update` event, sent to every connected member on any change) is the
  layout as that member sees it: guild, `my_permissions`, `my_role_ids`, every role (highest
  first), and the `categories` and `channels` they can see, in order, each channel with its
  `my_permissions` and `private`.
- Invites: 8-character codes, optional expiry (`maxAge` s, up to 30 days) and `maxUses`,
  claimed atomically. Asking again for the same settings within a day gives back your own
  unused one (as Discord does: Invite People asks each time it opens; `unique: true`, also
  bots', for a new one). At most 100 working invites per member and 1000 per guild (see Limits
  in guilds). Joining marks existing history read. Bans remove and block rejoining.
  The owner has to transfer ownership before leaving.
- **Vanity invite** (Discord's vanity URL, but no paid tier): a guild's own permanent link,
  `/invite/<code>`, that never expires and has no use limit. Only the owner sets, changes or
  removes it (`PUT /guilds/:id/vanity-url { code }`, null removes; Guild Settings → Invites,
  Vanity URL); anyone with Create Invite or Manage Guild reads it (`GET`, `{ code, uses }`),
  and Invite People shows it under the fresh link. It's columns on the guild
  (`vanity_code`, unique, `vanity_uses`), not a `guild_invites` row: no creator (the invite
  page says "You've been invited" without a name), it follows ownership, isn't in the invite
  list and can't be revoked there. Codes are 3–32 letters, digits and hyphens (not at either
  end), stored lowercase and matched in any case; `GET`/`POST /invites/:code` try ordinary
  codes first, and the two never overlap (setting a vanity refuses one an invite already
  has, in any case; new invite codes skip vanity ones). A new code starts again at 0 uses;
  a removed one stops working at once and is free for any guild. Logged as `vanity_update`
  `{ before, after }`. Bots: `GET /guilds/{id}/vanity-url` and `vanity_url_code`.
- **Invite embeds:** an invite link in a message (`utils/inviteLinks.js`: this app's host or
  `*voicaw.com`, path `/invite/<code>`) gets a card under it (`guild/InviteEmbed.jsx`, from
  `UrlPreviews`): the guild's icon, name, member count, and Join Guild (joins, opens the guild)
  or Go to Guild; membership comes from `guildList`, so it flips as soon as you join. Data is
  `GET /invites/:code`, asked once per code per session (`fetchInvitePreview`). In guild
  channels it loads at once; in DMs and group DMs (`ChatPane` `encrypted`, default true) it
  loads at once too, unless Settings → Privacy's "Show guild invites and events in DMs and
  group DMs straight away" is turned off (per device, on by default; `utils/privacy.js`, applies live):
  then it waits for a tap on Show, since asking tells the server which invite an encrypted
  message held.
- **Invite links on other sites** (Discord, Slack, Telegram...): their link previewers don't
  run the app, so nginx sends them (by user agent, a `map` in `website/nginx/app.voicaw.com`) on
  `/invite/<code>` to `GET /api/invite-embed/:code` (no login): a bare page whose Open Graph tags
  make the card, "Join <guild> on Voicaw", "You've been invited to join <guild> · N members",
  the guild's icon (or the app's logo) and the app's purple. Anyone with a link sees those
  three things; never who made the invite. Unknown or used-up codes get a 404 saying so, no
  guild. People's browsers get the app as before; voicaw.com's invite links redirect here
  first (previewers follow it). Discord caches a link's card for a while, so a renamed guild
  can show its old name in links already posted.
- Messages have the DM row shape (`sender_*`, `parent_*`, `reactions`, `edited`) so
  `MessageList` can show both; content is plain text up to `maxPlaintextLength` characters.
  Authors edit; authors or Manage Messages delete. Reactions are plain emoji, one of each per
  person.
- Unread: `guild_channel_reads` holds each member's last read message per channel;
  `GET /guild-unread` counts newer messages by others. Sending marks your own channel read.
- Icons: `GET /upload_guild_icon` (Manage Guild, image, 8MB) signs `guild-icons/src/<guild id>`
  (never the live key, so an unprocessed file is never shown as the icon); then
  `PATCH /guilds/:id {iconUploaded: true, iconCrop}` has the server make it a square WebP like a
  profile picture (`avatarImage.js`: cut to `iconCrop` from the cropper, or the middle; animation
  kept), written to `guild-icons/<guild id>`, deletes the original (a refused one too, leaving
  the icon as it was) and bumps `icon_version` (use it as `?v=` to bust caches). `icon: null`
  deletes the icon's file.
  Guild Settings opens a picked icon in the cropper first (see Picture cropper in `docs/client.md`).
- **Client:** routes `/guild/:guildId/:channelId?` (`guild/GuildView.jsx`; without a channel it
  opens the last one viewed there, `localStorage guildChannel:<id>`, or the first text one) and
  `/invite/:code` (`guild/InvitePage.jsx`; logged out, that URL shows the login form, then the
  invite). `hooks/useGuildList.js` (in `Layout`, exposed as `LayoutContext.guildList`) holds the
  guild list, the layouts opened so far, and unread counts, kept current by `onGuildEvent`
  (`ws-client`, every `guild_*` event). `Sidebar` is the guild rail (guild icons with unread
  pills, `+` → `AddGuildDialog`: create or join). `guild/GuildSidebar.jsx` is the channel column
  (header menu: invite, settings, create channel/category, leave; collapsible categories,
  remembered in `localStorage collapsedCategories`; edit buttons for Manage Channels; what's
  offered follows `my_permissions`). Private channels show a lock (`guild/ChannelIcon.jsx`).
  `hooks/useChannel.js` is `useConversation` for a channel (plain text, same shape), and both
  DMs and channels render through `ChatPane.jsx` (message list, composer, reactions, action
  sheet; `useReactions` takes `saveReaction`/`deleteReaction`, so DMs encrypt and guilds
  don't). Names take the colour of the member's highest coloured role (`memberColor`; none:
  the normal colour), in chat (`nameColors`) and the member list. A channel without Send
  Messages shows a notice instead of the composer. `guild/MemberList.jsx`: grouped under
  hoisted roles, then Online, Offline; click for a card floating over the chat beside the list
  at the row's height (on phones, below the row; the rows never move; `hooks/useFloatingCard.js`,
  shared with group DMs' members; `guild/MemberCard.jsx`, which a name or picture in the guild's
  chats opens too), closed by a click
  elsewhere or Escape, with roles (add/remove below your
  rank; + opens the roles to add under a search box that takes the focus, Enter adding the
  first match, Escape closing it) (a panel over the chat on mobile). Message, friends, Make
  Owner / Kick / Ban, Block and Report are in the person's right-click menu (held on a phone;
  `utils/personMenu.js`, see Right-click menus in `docs/client.md`), the same on a row as on a
  message's picture or name. Guild Settings
  (`GuildSettingsDialog`, 2026-11-19, once its tabs no longer fitted) is a list down the left
  of the pages you have permission for, grouped as Settings' are, the open page beside it:
  Guild (Overview, also the join log, see Join log; Roles, `RolesSettings`: drag or arrows to
  reorder, colour swatches, permissions; Invites), Emoji and sounds (Emoji, `EmojiSettings`;
  Soundboard), Features (Levels, Watch Together), Moderation (Bans), then below a line Import
  and, for the owner, Delete guild (out of Overview). A group with nothing left is hidden. The
  dialog has a fixed height; nothing in it may make it wider (the guild's name is cut with an
  ellipsis, labels wrap, and the page is a CSS container, so Roles stacks by the room it has,
  not the window's width). On a phone it's one pane at a time: the list, then a page over it
  with Back (`e2e/guildsettings.mjs` checks all of this). A channel's settings have a
  Permissions tab (`ChannelPermissions`: private toggle, ✕ / / ✓ per role or member). Dialogs use `guild/Modal.jsx`; styles are
  `assets/css/guilds.css`. Attachments in channels still go through the encrypted upload (the
  key is in the plain message, so anyone in the channel can open them); plain uploads can come later.
- **Bots** (`docs/bots.md`) are members with `bot` set: a BOT tag in the member list and on
  their messages (which can have embeds and files, drawn like webhooks'), no Message or Make
  owner on their card, and their own role (`bot_id`), which `RolesSettings` explains and won't
  delete and the member card won't give or take. The guild actions (send, delete, pin, react,
  kick, ban, channels, roles, overrides, threads, invites) are functions the bot API shares
  (they throw `ActionError`), so a bot follows the same permission and rank rules as anyone.
- **Audit log** (`server/auditLog.js`, `routes/auditLog.js`, `guild_audit_log`), like Discord's:
  who did what, to what, when. Routes call `logAudit` inside their transaction: message deletes
  (anyone's, own included; whose it was, who deleted it, channel, when it was sent, **never its
  text**; a webhook deleting its own with its token is the actor), pins/unpins, kicks, bans and
  unbans, member role changes, moving someone to another voice channel (or a bot taking them
  out), ownership transfer, roles (create/change/delete, with what
  changed), channels and categories (create/change/delete), channel overrides (before/after),
  invites (create/revoke), emoji, webhooks, guild name/icon. Not logged: reordering roles,
  channels and categories, joins and leaves, edits, reactions, joining and leaving voice. `details` keeps names as
  they were. Kept for good (deleted with the guild); the owner alone (not Administrator: they
  could hide their own doings) can clear entries older than 30/90/365 days or all (`POST
  /guilds/:id/audit-log/clear { olderThanDays }`, `clearAuditLog`), which logs an
  `audit_log_clear` entry. An entry about a channel shows only to those who can see it; once
  the channel is deleted (who could see it goes with it), only administrators and the owner see
  its entries, but for its `channel_delete`, which everyone reading the log sees unless
  @everyone was denied View Channel there (security audit, 2026-11-19).
  Reading (`GET /guilds/:id/audit-log?before&limit&actions=a,b&userId`, `{ entries, users,
  webhooks, next }`) needs View Audit Log (owner and Administrator have it); an entry about a
  channel shows only to those who can see it, and once the channel is deleted, only to
  administrators if it was private then (`private` column). Client: guild menu → Audit Log
  (`guild/AuditLogDialog.jsx`; wording in `utils/auditLog.js`), filters by who and what, rows open
  to show what changed, Load more.
- **Guild rail order** is per member (`guild_members.position`; `PUT /guilds-order` with every
  guild id, top first; new guilds go at the bottom). `GET /guilds` and `GET /emojis` follow it.
  In the rail, guilds are dragged into order (`hooks/useDragReorder.js`, on
  `hooks/usePointerDrag.js`, which channel dragging shares: a mouse drag after a few pixels, a
  touch drag after holding still, so swiping still scrolls; the click after a drop is swallowed).
- **Guild folders** (2026-10-27, as Discord's): each member's own folders in the rail
  (`guild_folders` (user_id, id, name, color) and `guild_members.folder_id`; a folder's guilds
  sit next to each other in `position`). `GET /guild-folders` → `[{ id, name, color, guildIds }]`
  (folders with no guild left, after leaving them, aren't listed); `PUT /guilds-order` takes
  `folders` beside `guildIds` and replaces them all (each guild in one folder at most, its
  guilds adjacent in the order, ids positive integers made by the app, names up to 100, colour
  0xRRGGBB or null); without `folders` they stay as they are (older apps). `guild_order` carries
  `folders` when they were sent. Client: `utils/guildFolders.js` turns guilds and folders into
  the rail's items (`buildRail`; a folder left with one guild shows as that guild and goes on
  the next save) and back (`railLayout`), and works out drops (`dropTarget`, `applyDrop`);
  `useGuildList` keeps `folders`, `rail` and `saveRail(items)`; `hooks/useRailDrag.js` drags.
  Dropping a guild on the middle of another makes a folder (a ring shows on the target and the
  dragged icon shrinks), on a closed folder (or an open one's lower half) puts it in, between
  rows moves it (a line shows where; between an open folder's guilds is inside it); a folder
  drags whole. Closed, a folder shows its first four guilds small, in its colour, with their
  unread pill, mention count and voice speaker added up (and the open guild's tall pill); a click
  opens it (open folders are per device, localStorage `openGuildFolders`, keyed per server), its
  guilds on a pill below it. Its menu (`guild/FolderMenu.jsx`): Mark Folder As Read, Folder
  Settings (`FolderSettingsDialog`: name, colour from the role swatches) and Ungroup Folder
  (not Discord's: easier than dragging each guild out on a phone). `e2e/guildfolders.mjs`.
- **Custom emoji** (`routes/guildEmojis.js`, `guild_emojis`): per guild, plain images (not
  encrypted) in the public `emojis` bucket at `emojis/<id>`, written `<:name:id>` in messages
  (DMs too, inside the encryption). Rendering only needs the id (`emoji/customEmoji.js`
  `customEmojiUrl`), so it never waits for a list; a deleted one's image is removed and it shows
  as `:name:`. Adding is two steps: `POST /guilds/:id/emojis {name, type, size}` makes an
  unavailable row and returns a signed URL for the original (`emojis/src/<id>`, up to 10 MB);
  after the upload, `POST .../ready` has the server shrink it (`server/emojiImage.js`, `sharp`:
  at most 128×128, never enlarged, WebP; animated GIF/WebP stay animated; limits on pixels and
  frames so a small file can't decode into something huge), store it as `emojis/<id>`, delete
  the original and send `guild_emojis_update`. Not an image: the emoji is dropped (400).
  Unfinished uploads (and their originals) are cleared after an hour; deleting one deletes its
  original at once (and again once its upload URL has run out). Limits: 200 per guild,
  PNG/GIF/WebP/JPEG/AVIF, names 2–32 of `[A-Za-z0-9_]`, unique per guild. Manage Emoji (`MANAGE_EMOJIS`) adds, renames and deletes; members of a guild can use
  its emoji anywhere. The client keeps them in `useGuildList` (`emojis`: all of them fetched at
  login, again when a guild new to the list is added, as on joining one, and after the websocket
  reconnects; `guild_emojis_update` in between), and `Layout` provides
  `CustomEmojiContext` (`emoji/customEmojiContext.js`: by guild in rail order, and by id).
- **Soundboard sounds** are per guild too, managed with the same Manage Emoji in Guild Settings
  → Soundboard, and played in voice channels: see Soundboard in `docs/voice-and-calls.md`.
- **Channel and category menus** (like Discord's): right-click a channel or category in the
  channel list, or touch and hold on a phone (where there are no cog buttons: the menu is the
  only way in). `ContextMenu.jsx` draws every such menu (see `docs/client.md`): floating with submenus beside it on a
  computer (hover, click or arrow keys), a bottom sheet on a phone (a submenu replaces it, with
  Back). `ChannelMenu`: Mark As Read (`POST /channels/:id/read { latest: true }`), Mute Channel
  ▸ / Unmute, Notification Settings ▸ (see Mentions), Copy Link (`channelLink`: this site's
  address in a browser; from the desktop and Android apps, whose own addresses only open inside
  them, the address of the server's API, app.voicaw.com for the built-in one: `shareOrigin`), Copy Channel ID, and with Manage Channels Edit, Duplicate
  (`CloneChannelDialog`) and Delete (voice channels too: their chat, see Voice channels' chat).
  A voice channel's Edit also has its bitrate, user limit and voice region (see Channel settings
  and Voice regions in `docs/voice-and-calls.md`).
  `CategoryMenu`: Mark
  As Read, Mute Category ▸ / Unmute Category (see Muted categories in `docs/messages.md`), Collapse/Expand, Copy Category ID (the bot API's: offset by 2^40, see Ids in
  `docs/bots.md`), Edit, Create Channel, Delete. The Copy … ID items (here, on guilds, threads
  and people: `utils/copyId.js`) copy the ids bots know them by, as Discord's Developer Mode
  does (always shown here). On a phone the long press shares the
  touch with dragging (`usePointerDrag` `onLongPress`): hold and lift opens the menu, hold and
  move drags (with Manage Channels). The list's **empty space** has its own menu (right-click,
  or hold on a phone): Create Channel and Create Category (Manage Channels), Invite People.
- **A guild's menu on the rail** (`guild/GuildMenu.jsx`, right-click its icon or hold it on a
  phone; hold and move still drags it, `useDragReorder` `onMenu`): Mark As Read (every unread
  channel), Invite People, Mute Guild ▸ / Unmute Guild (see Muted guilds in `docs/messages.md`),
  Notification Settings ▸ (your level for the guild), Guild Settings,
  Audit Log, Copy Link (`guildLink`), Copy Guild ID and Leave Guild, as your permissions allow; the dialogs
  live in `Sidebar` (the menu closes on a pick). It loads the guild's layout first if it isn't
  open yet.
- **Duplicating a channel** (Discord's Clone Channel): `POST /guilds/:id/channels/:c/clone
  { name? }` (Manage Channels) makes a channel just below it with the same type, topic,
  category and overrides, none of its content; copying overrides needs Manage Roles, and every
  bit they allow or deny must be one you have in the guild. Logged as `channel_create` with
  `clonedFrom`.
- **NSFW channels:** a text, list or document channel can be flagged NSFW (`guild_channels.nsfw`;
  `nsfw: true` on create or `PATCH`, Manage Channels; the channel dialog's "NSFW channel" switch;
  kept by Duplicate; logged as an `nsfw` change). The header shows a red NSFW tag. Its media is
  covered with "NSFW" for everyone until clicked or tapped (`MediaCover.jsx`, the same cover as
  spoilers, see Spoilers in `docs/uploads.md`): uploaded images and videos, GIFs, other sites'
  images, webhook embed images and files, and YouTube players (which load nothing from YouTube
  until uncovered). Emoji, avatars and text aren't covered. It's worked out when drawn, not stored
  in messages: `GuildView` (and each guild search result) puts the channel's flag in
  `NsfwChannelContext`, and `hooks/useMediaCover.js` gives each piece of media its cover: a
  spoiler gets the one "Spoiler" cover (never two), otherwise "NSFW" unless Settings → Content's
  "Blur media in NSFW channels" is off (`blurNsfw`, an account preference: see Account
  preferences in `docs/client.md`). Flagging or unflagging a channel changes its old messages
  too.
- **Age gate** (2026-10-05, for Google Play and the terms' 18+ rule): an NSFW channel, and a
  thread in one, shows `guild/NsfwAgeGate.jsx` instead ("I am 18 or over", Continue / Go back)
  until the account's `adultConfirmed` preference is set (Settings → Content can set or clear
  it). Only that answer is kept, never a date of birth or an age (the user's wish). While gated,
  nothing of the channel loads (`useChannel` gets no channel id, so nothing is marked read
  either), its pins and threads buttons are hidden, and guild search leaves out its results with
  a note saying how many. "Loading…" shows until the preferences have loaded, so someone who
  ticked never sees the gate flash. It's a client-side check: the API still serves an NSFW
  channel to any member (bots included), as Discord's does.
- **Not done yet:** search dates (see Guild search), muting a category, a list of your
  recent mentions. Voice: see
  Voice channels.

## Limits in guilds

Security audit, low findings L4 (2026-11-19): `server/guildLimits.js` limits what one account
does in guilds through the app (in memory, `rateLimit.js`, off in tests but
`test/guildLimits.test.js`), so one member can't flood a guild's channels, audit log, layout or
pushes. Over a limit the request gets a 429 with Retry-After and the app shows the server's
"too many attempts". Bots have the bot API's own buckets (`docs/bots.md`).
- Per account: 10 new guilds an hour; 30 invites an hour; 60 channels, categories, copies of
  channels and roles per 10 minutes; 60 messages and 120 reactions a minute; 20 threads per 10
  minutes; 30 searches a minute; 120 tasks per 10 minutes, 30 task comments a minute; 30 new
  documents per 10 minutes and 600 live-editing requests a minute (a 429 only delays the batch,
  Live editing); 10 event starts and ends per 10 minutes; bots' autocomplete 30 per 10 seconds.
- Caps per guild (Discord's), checked in the transaction that adds one: 500 channels and
  categories together (threads don't count), 250 roles (@everyone and bots' roles included),
  1000 working invites and 100 per member; a task has at most 500 comments. A guild already
  over one keeps what it has.

## Join log

Discord's join messages, off until a guild turns them on, plus leaves if it wants.
- **Settings** (`guilds.join_log_channel_id`, null = off, and `join_log_leaves`): Manage Guild
  picks one of the guild's text channels they can see (a hidden one is refused like a wrong id) in Guild Settings → Overview → Join log
  (`GuildSettingsDialog` `JoinLog`, saved as soon as it changes) or turns it off, and whether
  leaves are posted too (`PATCH /guilds/:id { joinLog: { channelId, leaves } }`, either left
  out = unchanged; `server/joinLog.js` `setJoinLog`, an action that throws `ActionError`).
  The layout carries them as `join_log: { channel_id, leaves }`. Changes are in the audit log
  (`guild_update`, `changes.join_log` as channel names, `changes.join_log_leaves`). Deleting the
  channel turns the join log off (`deleteChannelContents`).
- **Rows** (`logMembership`, after the join or leave is saved; never throws): a `guild_messages`
  row with `system` `'member_join'` or `'member_leave'`, the person as sender, no content, sent
  as `guild_message_new`, so only those who can see the channel get it, and it's unread like
  a message (never a push). Your own join is read for you. Joins are through an invite (or a
  vanity code) and bots being added; the owner creating the guild isn't one. Leaves are
  everything through `removeMember`: leaving, a kick, a ban, a deleted account. All are worded
  "left", on purpose: the channel would otherwise tell everyone who can see it what moderators
  did, which only View Audit Log may see. Guild search leaves the rows out. Deleting one needs
  Manage Messages, even your own (deletes of system rows aren't in the audit log; the same for
  "started a thread" rows).
- **Client:** `guild/JoinLogNotice.jsx` (from `MessageList`): a green arrow (red for a leave),
  "**Name** joined the guild." and the time; the name opens the profile card.
- **Bots:** joins are Discord's message type 7 (USER_JOIN), leaves type 0 with no content
  (Discord has none), and the channel is the guild's `system_channel_id` (see `docs/bots.md`).

## Voice channels' chat

Like Discord's: every voice channel is also a chat (built 2026-10-06), its messages kept like a
text channel's (`guild_messages` with the voice channel's id; unencrypted, like the rest of a
guild). Anyone who can see the channel reads it, and posts with Send Messages, in the call or
not; nothing about it depends on who's connected.
- **Server:** a voice channel is a chat channel wherever messages are checked
  (`routes/guildMessages.js` `CHAT_TYPES`: history, send, pins, mark read; typing, interactions
  and slash commands, guild search, webhooks, the gateway's message events). Unread counts,
  mentions, pushes, mutes and notification levels needed nothing: they never looked at the type,
  and deleting a channel already deleted its messages. **No threads** from voice channels (as in
  Discord). Its overrides take the message permissions too (Send Messages, Add Reactions, Manage
  Messages, Pin Messages: `client/src/utils/permissions.js` `CHANNEL_PERMISSION_ITEMS.voice`).
- **Client:** `?chat=1` on a voice channel's URL opens `guild/VoiceChatPane.jsx` beside the voice
  page, in the member list's place (thread-pane's layout; on a phone it covers the voice page,
  and Back closes it). `GuildView` loads the channel's `useChannel` only while it's open, so
  only then is it marked read. Opened from the header's chat button (with the bell and pins
  buttons, which voice channels now have too), or the channel list's chat button on a computer
  (it opens the chat without joining, unlike clicking the channel; shown on hover, and always
  while the chat is unread), or, while you're in the channel, the voice bar's chat button above
  the user panel (`VoiceBar`, phones too: opens or closes it, with a dot while it's unread, muted
  channels only for mentions). The channel list shows a voice channel unread unless its chat is
  open. On a computer the last choice is kept (`localStorage` `voiceChatOpen`): a voice channel
  then opens with its chat. A search result in one opens its chat.

## Threads

Discord's (public) threads in text channels: a side conversation started from a message, or on
its own, that opens beside the channel. Not encrypted, like the rest of a guild.
- **A thread is a channel**: a `guild_channels` row of type `'thread'` (migration 10 added the
  type) with `parent_id` (its text channel; no category, no position), `owner_id` (who started
  it), `starter_message_id`, `created_at`, `last_activity` and `archived`. So its messages,
  replies, reactions, edits, pins, polls, mentions, unread counts, mutes, notification levels,
  typing and read markers are a channel's, through the same routes (`/channels/<thread
  id>/messages`...). It never appears in `channels` of a layout, and the channel routes (edit,
  clone, move, overrides, `/layout`) don't know it (404). Deleting the channel deletes its
  threads (`deleteChannelContents`).
- **Permissions:** a thread has no overrides: `getOverrides` gives it its channel's, so whoever
  sees the channel sees its threads (a private channel's threads are private). Two new
  permissions, both channel permissions and on for @everyone (migration 10 adds them to old
  guilds): **Create Threads** (`CREATE_THREADS`) and **Send Messages in Threads**
  (`SEND_MESSAGES_IN_THREADS`), which in a thread stands for Send Messages (`threadPermissions`,
  applied by `getChannelAccess` and to a layout thread's `my_permissions`), so a read-only
  channel can still have open threads. Its starter renames and archives it; Manage Messages in
  the channel renames, archives and deletes anyone's (and moderates its messages as usual);
  anyone who may post in it unarchives it.
- **Starting one** (`server/threads.js`, `routes/threads.js`): `POST /channels/:id/threads
  { name (1–100 characters, free text), messageId? }`. From a message: one thread per message
  (409), not from a system row. On its own: a `"thread"` system row goes in the channel as its
  starter (its content is the name at the time; "X started a thread: name. See all threads"),
  which only Manage Messages deletes (its starter can't: system rows' deletes aren't logged).
  Starting one is in the audit log (`thread_create`; also `thread_update` with what changed,
  and `thread_delete`), under the channel.
- **Members** (`guild_thread_members`): whoever started it, posted in it, was mentioned in it by
  name (`<@id>`, not roles or @everyone), or pressed Join. Members have it under its channel in
  the channel list and get unread counts for it (`/guild-unread` leaves out threads you're not
  in); others find it from the message's line or the channel's Threads list. Pushes: a mention
  always (with the usual levels); other messages only to members, by the thread's own level, else
  the channel's, else the guild's, and a muted channel mutes its threads. The push opens
  `/guild/<g>/<channel>?thread=<id>`. `PUT` / `DELETE /threads/:id/member` joins and leaves.
- **Archiving:** archived by hand (`PATCH /threads/:id { archived }`) or after a week with no
  messages (worked out when read, `AUTO_ARCHIVE_SECONDS`: no timer); posting brings it back.
  Archived threads leave the layout and channel list but stay readable, under Archived in the
  Threads list.
- **API:** `GET /channels/:id/threads` (all of a channel's, active and archived, most recently
  active first, at most 200, with `joined`), `GET /threads/:id` (`{ thread, starter }`: the
  message it started from, null if gone or started on its own), `PATCH` (`name`, `archived`),
  `DELETE` (Manage Messages; takes its messages and its "started a thread" row). A thread is
  `{ id, guild_id, parent_id, name, owner_id, starter_message_id, created_at, last_activity,
  archived, message_count }` (+ `joined`). A message a thread started from has `thread` (that
  object; null otherwise). Layouts have `threads`: the active ones in channels you can see,
  with `joined` and `my_permissions`. Events: `guild_thread_update { thread }` (to the
  channel's viewers, on start, rename, archive and every message, so counts stay live),
  `guild_thread_delete { channelId, threadId }`, `guild_thread_member { threadId, joined }`
  (to your own devices).
- **Client:** `?thread=<id>` on a text channel's URL opens `guild/ThreadPane.jsx` in the member
  list's place (on a phone it covers the channel, with Back): header (name, #channel, Archived,
  Join, a menu: Join/Leave, Rename, Archive/Unarchive, Copy Link, Copy Thread ID, Delete, and on
  a computer full view and close), and a `ChatPane` over `useChannel({ side: true })` (the "side
  chat" in presence, `setSideChat`, so a thread on screen isn't pushed either). As in Discord, the
  chat starts with the thread itself (`ThreadStart`, given as `ChatPane`'s `listHead`, drawn by
  `MessageList` above the first message once history reaches it): its name, who started it and
  the starter message drawn as a message, all one scrolling list with the thread's messages.
  **Full view** (computers only, `&full=1`, Discord's "open in full view"): the header's expand
  button gives the thread the whole page, the channel and its header aren't shown (nor loaded:
  `GuildView` passes no channel to `useChannel`, so it isn't marked read or "active" meanwhile);
  the button or the header's #channel go back. The channel list opens joined threads this way. `ThreadContext` (`contexts.js`, from `GuildView`)
  gives the channel's messages Create Thread (right-click menu and phone action sheet;
  `guild/ThreadDialog.jsx` suggests a name from the message), the line under a starter message
  (`guild/ThreadSummary.jsx`: name, message count, last activity), and the header's threads
  button (`guild/ThreadList.jsx`: Active and Archived, Create). `useGuildList` keeps layouts'
  `threads` current and counts only joined threads as unread; `GuildSidebar` lists joined ones
  under their channel (a collapsed category still shows a channel with an unread thread).
- **Not done yet:** private threads, forum channels, threads in document channels, webhooks
  posting into threads, searching thread messages (guild search covers text and voice channels only),
  `<#thread>` links (they show as #unknown-channel), choosing the auto-archive time, a thread's
  own notification settings in the UI (the API takes them like a channel's).

## List channels (tasks)

Guilded's lists as a guild channel type, `list`: a board of tasks, each with a title (200),
description (4000, markdown like messages), assignees (up to 10), a due date (a day,
`YYYY-MM-DD`, no time zone), completion (who and when), subtasks (nested up to `MAX_DEPTH` 5
levels), and comments (2000). Not end-to-end encrypted, like the rest of a guild. A board holds
up to 2000 tasks.
- **Permissions are the board's** (the channel's overrides, per role or member); a task has none
  of its own. View Channel sees the board (without it: 404, no events, not assignable), **Edit
  Tasks** (`EDIT_TASKS`, a channel permission, on for @everyone by default) adds, edits,
  assigns, completes, reorders, nests and deletes tasks; Send Messages comments ("Comment on
  Tasks" in a list channel's Permissions tab) and Manage Messages deletes others' comments
  ("Manage Comments"). Managing the board itself (rename, permissions, delete) is Manage
  Channels / Manage Roles as for any channel. So a read-only board is @everyone denied Edit
  Tasks with a role or member allowed it, and a private one is View Channel as usual.
- **Server** (`server/guildTasks.js`, `routes/guildTasks.js`; tables `guild_tasks` (tree:
  `parent_id`, siblings ordered by `position`), `guild_task_assignees`, `guild_task_comments`):
  `GET/POST /channels/:id/tasks` (every task flat, with `assignees` and `comment_count`; the
  client builds the tree), `PATCH /tasks/:id { title, description, dueDate, assigneeIds,
  completed }`, `PUT /tasks/:id/move { parentId, beforeId }` (not into its own subtasks or past
  the depth limit; renumbers that parent's subtasks and sends them all), `DELETE /tasks/:id`
  (with its subtasks and their comments), `GET/POST /tasks/:id/comments`, `PATCH/DELETE
  /task-comments/:id`. Assignees must be able to see the board. Deleting the channel (or guild)
  deletes its tasks; leaving a guild unassigns you from its tasks. Not in the audit log.
- **Labels** (2026-12-09): each board has its own labels (up to 50: a name of 1–30 characters,
  unique on the board whatever its case, and a colour, an RGB number like a role's), and a task
  carries up to 10. Edit Tasks creates, renames, recolours, deletes and applies them; deleting
  one takes it off every task. A new label without a colour gets the first of the colour picker's
  swatches the board doesn't use yet (`LABEL_COLORS`, the client's `COLOR_SWATCHES`, a test
  checks they match). Tables `guild_task_labels` (unique `(channel_id, name COLLATE NOCASE)`) and
  `guild_task_label_links`; tasks come with `label_ids`. Routes `GET/POST
  /channels/:id/task-labels`, `PATCH/DELETE /task-labels/:id`, and `labelIds` (the whole list)
  on `POST /channels/:id/tasks` and `PATCH /tasks/:id`; events `guild_task_label_upsert {
  label, created }` and `guild_task_label_delete { labelId }` (clients take the id off their
  tasks themselves). Deleting the channel deletes its labels. Client: rows show up to three
  labels beside the title, sorted by name, then "+N" (the title shortens first; screen readers
  hear the rest); on a phone up to two go on a second line with the due date. The task details'
  Labels row opens `TaskLabelPicker.jsx` (search, tick to apply, type a new name and Enter to
  create it, the pencil edits name and colour with a preview and how many tasks use it, delete
  asks first); `TaskLabelFilter.jsx` in the toolbar shows only tasks with any of the ticked labels
  (with the other filter; parents of matches dimmed), forgotten when the channel changes. Chips
  are `.task-label` with `--task-label` set to the colour: a tint of it behind text mixed with
  `--vc-fg`, so they read in light and dark themes. Helpers in `utils/taskLabels.js`.
- **Assignment notification:** whoever is newly assigned (never the person assigning) gets
  `guild_task_assigned` and a push (`type: 'task'`, "X assigned you a task (#board, Guild)", the
  task's title, url `/guild/<g>/<c>?task=<id>`, tag `task-<id>`; the desktop app shows it too),
  unless their notification level for the guild is 'none' or they're looking at the board
  (chat id `channel-<id>`, like a text channel).
- **Client:** `GuildView` shows `guild/ListChannelView.jsx` for a list channel (no member list
  there; the task details use that space). `hooks/useTaskBoard.js` loads and keeps the tasks
  (events, reload after a reconnect; moving and completing show at once and roll back if
  refused), `utils/taskTree.js` builds the tree and decides what shows (filters All / Open /
  Assigned to me keep a match's parents, dimmed; collapsed tasks in `localStorage
  taskCollapsed:<channel>`), where a drop lands and due-date urgency. Dragging a row (on
  `usePointerDrag`: mouse after a few pixels, touch after holding) onto a row's top or bottom
  30% puts it before or after, onto the middle makes it a subtask (last); below an open task
  with subtasks means its first subtask. `guild/TaskDetail.jsx` (beside the board; full screen
  on a phone; opened by `?task=<id>`, so links and notifications open it): completion, title,
  assignees (picker of the board's viewers, "Assign me"), labels, due date, description, subtasks,
  comments. `TaskBits.jsx` has the checkbox and due chip; styles are `assets/css/tasks.css`.
- **Bots** (2026-12-09) read and change tasks and comments through the bot API and get their
  events on the gateway, by the same rules (the routes' actions are shared; see List channels'
  tasks in `docs/bots.md`). They can't make, change or delete list channels.
- **Not done yet:** a list of everything assigned to you across boards (and unread/assigned
  badges in the channel list), notifications for comments, due-date reminders, recurring
  tasks, moving a task to another board, keyboard reordering, and tasks in guild search.

## Document channels

Guilded's docs as a guild channel type, `doc`: a feed of documents, newest first, each a card
(cover image if it has one, title, author and date, a plain-text excerpt, reactions, reply
count) that opens to the document, with reactions and a thread of replies that are ordinary
chat messages. Documents are **full markdown** (not Discord's subset): every heading level,
tables, task lists, rules, plus the app's `__underline__` and `||spoilers||`. Not end-to-end
encrypted, like the rest of a guild. A title is 200 characters, a document 100,000 (the routes
take a 1 MB JSON body, `server/index.js`), a channel holds 1000.
- **Permissions are the channel's:** View Channel sees the feed (without it: 404, no events),
  **Create Documents** (a channel permission, on for @everyone) writes new ones and edits your
  own, Manage Messages ("Manage Documents and Replies") edits and deletes anyone's (and their
  replies), Send Messages replies, Add Reactions reacts. Taking Create Documents away also stops
  editing your own. **Others can edit** (`guild_documents.open_editing`, off by default; the
  author or Manage Messages ticks it, when writing one or in the editor's bar) lets everyone with
  Create Documents in the channel edit it too; deleting it and changing that stay the author's
  (and Manage Messages').
- **Link addresses** (security audit, 2026-11-18): the editor draws links itself (ProseMirror,
  not React), so `documentSchema.js` `safeHref` keeps only http(s), mailto and relative
  addresses, as the read view's react-markdown does: any other link is drawn without its address
  (it stays in the markdown, so nothing is lost), isn't taken from pasted HTML, and the toolbar's
  Link does nothing with one. Otherwise a `javascript:` link would run as the app when clicked in
  a locked editor (connecting, or the document deleted). Live editing's server refuses a step
  bringing such a link, or a picture whose address isn't http(s) or relative
  (`documentCollab.js` `unsafeAddress`, 2026-11-19); one already in the markdown stays.
- **Server** (`server/guildDocuments.js`, `routes/guildDocuments.js`; tables
  `guild_documents`, `guild_document_reactions`): `GET/POST /channels/:id/documents` (cards: no
  `content`, `content_start` = its first 1000 characters, `reply_count`, `last_reply_at`,
  `last_reply_id`, `reactions`, `open_editing`), `GET/PATCH/DELETE /documents/:id`, `POST
  /documents/:id/reactions`, `DELETE /document-reactions/:id` (own only). The cover is an upload
  of ours (`<S3_ENDPOINT>/uploads/…`, an encrypted channel attachment's URL with its key, like
  images in messages). A whole-document save (`PATCH`, the app no longer sends one: it edits
  live, below) needs `version` (the one the edit started from; every save bumps it): a stale one
  is 409 with the newer `document`, so nobody's save is silently overwritten. Deleting is in the
  audit log as `document_delete` (never its title or text) and takes its replies and reactions.
- **Live editing** (`server/documentCollab.js`, the `/documents/:id/collab` routes;
  client `documents/documentCollab.js`, `documents/collabCursors.js`): everyone editing a
  document sees the others' changes as they type, their carets (with their names) and
  selections, and their pictures in the editor's bar. ProseMirror's collab model, the server the
  authority (no CRDT): a session per document being edited, in memory only, holds the document
  (as a ProseMirror node in the editor's own schema) and its steps, numbered by version. An
  editor `POST`s `collab/steps` made on the version it has; the server applies them (refusing a
  step that doesn't fit the schema, or one taking the document past 100,000 characters: 400) and
  sends them to the session's editors only (`guild_document_steps`); a stale version is 409, and
  (kept and sent on as ProseMirror writes each step back, never the JSON as it came, which could
  carry padding; the session keeps its last 2000 steps or 4 MB of them, whichever is less),
  the editor fetches what it missed (`GET collab/steps?since=`), rebases and sends again. The
  first editor starts the session from their parse of the stored markdown (`POST collab` with
  `doc` and `basedOn`, after a 409 `needsDoc`): the server has no markdown parser (that's the
  page's remark pipeline), only the schema and the writer (`documentSchema.js` and
  `documentSerializer.js`, loaded from `client/src/documents/` with `import()`: those two
  import only packages, with `.js` on every path, so keep them that way). **The server saves**
  the markdown itself 2 s after the last change (at most every 10 s while typing goes on), with
  the title, cover and Others can edit (`collab/details`, last change wins), and sends the save
  to the channel as before (`guild_document_update`, `guild_document_upsert`; `updated_by` is the
  last to change it), so the feed and readers follow along; the editors get
  `guild_document_saved` (the bar's "All changes saved"). A save that fails is tried again 2 s
  later; if it was the last one, as everyone left, the session is kept, with nobody in it, and
  the 15 s sweep tries until it's saved. There's no Save: Done closes the
  editor (after its last steps are confirmed), and an existing document's editor has no Cancel.
  Selections (`collab/presence`, at the server's version, mapped through the steps on each
  side) double as a 20 s heartbeat: an editor silent for 45 s is dropped, and the session ends
  (saved) when its last editor leaves. Who may edit is checked on every request (with the
  session's Others can edit, newer than the saved row); unticking it takes out at once those it
  let in (`guild_document_collab_end` to them; joining again is refused). A whole-document
  `PATCH` first saves the session (so its version check sees the live edits), then ends it: the
  editors load the document again. Deleting the document ends it too. An API restart loses
  sessions (at most the last 2 s of typing, which the editors still have): their apps join a
  new one and send what wasn't confirmed again if the document there is the one it was made on
  (otherwise they say some changes couldn't be kept); stopping the API (SIGINT/SIGTERM) saves
  first. Offline, the editor keeps what's typed and sends it once a request goes through. The
  session's starting document has to fit the 1 MB request limit (JSON is bigger than the
  markdown; plain 100,000-character documents fit), and its markdown the 100,000 characters.
  It's never taken on trust: when its markdown isn't the stored text (a doctored start, or a
  parse that writes back differently), the session is unsaved from the start with its starter
  as the last editor, so it's saved as their change rather than put down to whoever types next.
- **Replies are `guild_messages` with `document_id`** (null for every other message), so
  mentions, pushes (url `/guild/<g>/<c>?doc=<id>`), edits, deletes, reactions, polls (their
  "poll ended" row too) and the audit log work as in a text channel. `GET/POST
  /channels/:id/messages` in a document channel need `document` (query) / `documentId` (body),
  and a reply's parent must be in the same document; a text channel refuses one. No pins there.
  Unread counts the channel's new replies; opening the feed marks the channel read up to its
  newest reply. Guild search only searches text channels, so replies aren't searched.
- **Client:** `GuildView` shows `documents/DocChannelView.jsx` for a document channel (no member
  list): the feed, or `?doc=<id>` (the document, its replies in a `ChatPane` over
  `useChannel({ channelId, documentId })` beside it, tabs Document / Replies on a phone),
  `?doc=new` and `&edit=1` (the editor, live; a new one is a draft until Publish). `hooks/useDocuments.js` keeps the feed and an open
  document current. `DocumentMarkdown` (`MessageList.jsx`) renders a document with
  `remarkDocument` (`utils/remarkDiscord.js`) and the messages' mentions, emoji and attachments.
- **The editor** (`documents/DocumentEditor.jsx`, lazily loaded with ProseMirror,
  prosemirror-tables and prosemirror-markdown, its own chunk): title, cover (Add / Change /
  Remove; an image dropped on "Add a cover image" becomes the cover, one dropped on the text goes
  into it), a Word-like toolbar (text style, bold, italic, underline, strikethrough, code,
  spoiler, link, bulleted / numbered / checklist, quote, image, table with row/column tools,
  rule, undo/redo) and the usual shortcuts (Ctrl/⌘+B/I/U, Ctrl/⌘+S saves), plus markdown typed
  as in a message turning into formatting at once (`# `, `- `, `1. `, `[ ] `, `> `, `` ``` ``,
  `---`, `**x**`…; `documents/editorSetup.js`). Images (picked, pasted or dropped) and the
  cover are uploaded encrypted like attachments; they (and the cover and pictures on the page)
  have the picture menu (right-click, or hold on a phone; Image menu in `docs/uploads.md`), and
  the text our spellcheck (see Spellcheck in `docs/client.md`). **Markdown is the format**:
  `documents/documentSchema.js` only has what markdown can hold (no colours, sizes or alignment,
  on purpose), `documentMarkdown.js` parses with the page's own remark pipeline
  (`documentText.js`) and writes markdown back (`documentSerializer.js`; a test checks every
  construct round-trips exactly). Styles are
  `assets/css/documents.css`. ProseMirror reads the selection from the browser's
  `selectionchange`, so a script pressing keys back to back must pause after one that only moves
  the selection (`e2e/docs.mjs` `move`); people can't type that fast.
- **Bots** (2026-12-09) read, write, edit, delete and react to documents through the bot API,
  reply through its message routes, and get their events on the gateway, by the same rules (the
  routes' actions are shared; see Document channels' documents in `docs/bots.md`). A bot's edit
  is a whole-document save: what people editing live had sent is saved first, then they load the
  bot's version (anything still on its way is dropped, with "some changes couldn't be kept"). Bots can't make, change or delete document channels.
- **Not done yet:** a document's history (old versions), mentions in a
  document notifying anyone, searching documents (and their replies), pinning or ordering
  documents in the feed, comments on a passage, and templates.

## Events

Discord's scheduled events (Discord has no calendar: its Events are a list), with a month
and a week calendar of them beside the list (Guilded's calendar channels may come later, on the same data). An event is in a voice channel of the guild or
somewhere else (optional free text: a place, a link; unlike Discord, it may be left out,
and then no place is shown), with a name (100), description (1000, markdown
like messages), start, end (required somewhere else), optional cover image, and how it repeats.
Not end-to-end encrypted, like the rest of a guild.
- **Seeing one**: a voice channel's event follows View Channel there (like the channel: 404, no
  events, left out of lists), one somewhere else every member.
- **Permissions**: Create Events makes events (in a voice channel also needs Connect there; both
  are channel permissions too, in voice channels' overrides, as in Discord) and lets you edit,
  start, end and cancel your own; Manage Events does it to anyone's (`canManage`). RSVPs:
  anyone who can see it. At most 100 events per guild; starts at most five years ahead.
- **Lifecycle** (`server/guildEvents.js`, sweep every 15 s, `startEventTimers`): scheduled ->
  active -> completed, or cancelled. Every event starts on its own at its time (unlike Discord,
  whose voice events wait for someone to start them; Start still starts one early), and the
  start push goes out then. One with an end ends on its own at it; a voice one without ends
  once its channel has stayed empty 5 minutes after someone was in it, or 12 hours after it
  started if nobody came (`UNATTENDED_SECONDS`; who came and since when it's empty are kept in
  memory: after a restart an empty one waits for someone again). End event ends any by hand. An
  occurrence whose end went by before it could start (the server was down) just ends. Only
  scheduled and active events are kept: one that ends
  or is cancelled is deleted (people are sent it with status `completed` / `canceled` first), a
  repeating one moves on to its next occurrence still to come, keeping the answers to the
  series (see RSVPs).
- **History** (built 2026-10-21): an occurrence that took place (it was on: started by its time
  or by hand, then ended) is kept in `guild_event_history` as it was (name, description, place,
  times, emoji, colour, how many were interested; `recordHistory`), a year, whatever becomes of
  the event, for the calendar's past days, where it's greyed. Cancelled ones and ones that never
  started aren't. `GET /guilds/:id/event-history?from&to` (at most 100 days) lists those the
  member can see (a voice channel's follow View Channel there); they go with their channel or
  guild. Who was interested isn't kept, only how many.
- **Repeating** (`server/eventRecurrence.js`, `client/src/utils/eventRecurrence.js`): Discord's
  recurrence rules and only its shapes: daily (optionally on some weekdays), weekly or every
  other week on one day, monthly on the nth weekday, yearly on a date. Occurrences fall on the
  event's time zone's wall clock (`timezone`, the creator's device's; bots' are UTC), so a weekly
  20:00 stays 20:00 across clock changes (a time skipped by one comes an hour later, a repeated
  one the first time). The start must be one of its days.
- **Occurrences** (reworked 2026-10-21, as iCalendar's, Google's and Outlook's): a repeating
  event is one row, the series, whose `start_time` / `end_time` are its current occurrence's.
  Every occurrence is named by its **original start**, when the rule puts it, even once moved
  (`occurrence_start` is the current one's); links name it by that date in the event's time zone
  (`?event=13&on=2026-10-27`: at most one a day, daily being the finest; `occurrenceOnDate`). A
  link without a date is the series: it opens on its next occurrence. Occurrences still to come
  that differ are `guild_event_occurrences` rows (sent as the event's `occurrences`): moved
  (`start_time`, `end_time`; between the occurrences either side, so they stay in order), with
  their own `name`, `description` or `location` (null: the series'), or `status` 'canceled'; at
  most 50 a series (`MAX_EXCEPTIONS`), dropped once their date has gone by. Editing or
  cancelling a date asks which ones, as calendars do: **this event** (`PUT
  /guild-events/:id/occurrence { occurrence, ... }`, `POST .../skip { occurrence }`), **this and
  following** (`PATCH /guild-events/:id?from=<original start>`, `DELETE ...?from=`), or **all
  events** (as before). "This and following" from a later date ends the series there (`until`,
  sent to bots as the rule's `end`) and makes a new event from then on (`splitEvent`, the same
  creator; `continued_as` on the old one): answers to the series carry over, and so do
  later dates' own changes and answers unless its times or rule changed. Once the old one has no
  dates left it's deleted, and `guild_event_redirects` sends its id to the new one (old links
  still open). From the current date, "this and following" is all of it. Editing every date with
  a new start, rule or time zone re-anchors the series and drops single dates' changes and
  interest (`revision` goes up, so apps forget theirs too; the editor says so); other edits keep
  them. A started occurrence is only edited or cancelled as a whole.
- **All day, emoji, colour** (the app's own; Discord has none, so bots neither see nor set
  them, and theirs have the defaults): `all_day` events cover whole dates on their maker's
  calendar: `start_time` and `end_time` are midnights of `timezone` (always set for them; the
  editor sends the device's), the end the one after the last day. They may be made on a day
  that has begun (only the end must be to come). They're on (active) for their whole dates on
  their maker's calendar, midnight to midnight, in a voice channel or not: there's one clock on
  the server, so someone a time zone away sees one on during its maker's dates, which is also
  what its dates say. Their start sends no push (it would be at midnight), and a repeating one's next end is whole days on (`addDays`, so a clock change
  doesn't move midnight). They're shown as dates ("Tuesday 20 October 2026 · All day",
  `formatEventWhen`), on each of their days of the calendar (`eventsByDay`, before timed ones,
  as bars), dated as their maker meant wherever they're read (`dateIn`). `emoji` (Unicode or a
  custom `<:name:id>`, checked like a reaction's) is shown before the name (`EventEmoji`), and
  `color` (0xRRGGBB, the role swatches or any) tints its chip, dot and day-list entry on the
  calendar (`--event-color`). The editor has All day under the topic (dates only; moving the
  first day moves the last with it when the event is one day, or when the last would come
  first), and Emoji (the emoji picker) and Colour after the cover; the audit log shows changes
  to all three.
- **RSVPs** (built 2026-10-27, as Guilded's; they replaced Discord's Interested): each person
  answers **Going**, **Maybe** or **Can't go** (`rsvp` 'going' / 'maybe' / 'declined'), or
  nothing; its creator is going, at once. Discord's Interested is going or maybe: that's
  `user_count`, bots' user list and gateway events (`GUILD_SCHEDULED_EVENT_USER_ADD` when
  someone starts going or maybe), the history's count, and who gets a push when it starts
  (`type: 'event'`, the occurrence's name, "Starting now · place (Guild)", url
  `/guild/<g>/<voice channel>?event=<id>` (and `&on=<date>` for a repeating one), tag
  `event-<id>`), unless their notification level for the guild is 'none', and never the one who
  started it, nor for a start by hand more than a day before its time (a repeating one started
  and ended over and over would push each time; Start and End are limited too, see Limits in
  guilds). Leaving the guild (or deleting your account) drops your answers. Everyone who can
  see the event sees who answered what (the page's RSVPs tab, `GET /guild-events/:id/rsvps`).
  Single dates of a repeating event can be answered up to five years ahead, and one person may
  answer at most 100 of an event's dates differently from the series (`MAX_RSVP_DATES`).
  **Limits**: an event may cap how many go (`rsvp_limit`, 1–1000, the editor's "Limit how many
  can go"; per occurrence of a repeating one; the app's own, so bots neither see nor set it).
  Past it, those going are its **waitlist**, worked out when read, not stored: everyone going in
  the order they said so (`created_at`, which a changed answer renews, so saying going again
  goes to the back; the same second goes by user id), the first `rsvp_limit` going, the rest
  waiting (shown "Waitlisted"), so someone stepping down lets the next in at once (nobody is
  told yet), and a bigger limit lets more in. Waiting still counts as interested.
  On a repeating event (as Discord's interest was since 2026-10-20) RSVP opens a menu
  (`events/RsvpButton.jsx`): this event (the occurrence shown) or all events, each a submenu of
  the answers and Remove my RSVP. `guild_event_users` is your answer to the series (its `rsvp`;
  rows from before RSVPs are going); `guild_event_occurrence_users` is a date where yours
  differs (`rsvp`, null: no answer that date; `interested` mirrors going or maybe; migration 21
  turned older rows' 1s into going). An answer to all of them replaces any single ones; single
  ones go once their date has (and when the series is edited anew). Events carry yours, `rsvp`
  (the current occurrence), `rsvp_all` and `my_rsvps` ({ original start: rsvp }), plus, as
  Discord's interest for older apps (the desktop and Android apps carry their own copy of the
  client), `interested`, `interested_all` and `my_occurrences`; and everyone's for the current
  occurrence: `user_count`, `rsvp_counts` ({ going (with a place), maybe, declined, waitlisted
  }) and `waitlist` (user ids, first in line first). `GET /guild-events/:id?occurrence=<original
  start>` gives another date's counts, `.../rsvps?occurrence=` its answers. The client mirrors
  the server (`rsvpAfter`, `rsvpKept`, and `rsvpContinued` for an event "this and following"
  made; `utils/eventDisplay.js`).
- **Server** (`guildEvents.js` has the actions, shared with the bot API, throwing `ActionError`;
  `routes/guildEvents.js`; tables `guild_events`, `guild_event_users`, `guild_event_occurrences`,
  `guild_event_occurrence_users`, `guild_event_history`, `guild_event_redirects`; migration 17
  moved the old per-occurrence interest columns into them, 21 gave them RSVPs): `GET/POST
  /guilds/:id/events` (each with your answers, the counts (see RSVPs) and `occurrences`), `GET
  /guilds/:id/event-history`, `GET/PATCH/DELETE /guild-events/:id` (GET with `?occurrence=` or
  `?on=` adds that `occurrence`: still to come with its own values and counts, `{ status:
  'canceled' }`, the history's record if it took place, or null; PATCH and DELETE take `?from=`),
  `POST /guild-events/:id/start`, `/end`, `/skip { occurrence? }`, `PUT
  /guild-events/:id/occurrence { occurrence?, startTime, endTime?, name?, description?,
  location? }`, `PUT /guild-events/:id/rsvp { rsvp: 'going' | 'maybe' | 'declined' | null,
  occurrence? }` (an original start, or `1` for the current one; answers with your answers),
  `GET /guild-events/:id/rsvps` (`?occurrence=`; [{ user_id, rsvp: 'going' | 'waitlisted' |
  'maybe' | 'declined' }] in the order given), and as before RSVPs, for older apps, `PUT/DELETE
  /guild-events/:id/interest` (going / no answer) and `GET /guild-events/:id/users` (the
  interested's user ids). Events go to whoever can see the event (`guild_event_create` /
  `_update` / `_delete`, `guild_event_interest` with `rsvp`, `rsvpAll`, `rsvps`, the same as
  interest (`interested`, `interestedAll`, `occurrences`), `changed`, `userCount`, `rsvpCounts`
  and `waitlist`); moving one to a channel someone
  can't see is a delete for them. Audit log: `event_create`, `event_update` (changes, the
  channel by name, cover and repeat notes: `split` for "this and following", `shortened` for
  cancelling them), `event_delete`.
  Deleting a voice channel deletes its events (a delete is sent), deleting the guild all of
  them. Covers are uploads (like a document's: encrypted like a guild attachment, its URL with
  the key), linked as upload kind `event`, so the file goes with the event.
- **Client**: `hooks/useGuildEvents.js` (in `GuildSidebar`) keeps the guild's events. The channel
  list starts with Calendar, and under it the events on now (`.guild-live-events`, "Happening
  now": their colour's dot, emoji and name; a click opens the event), and under a voice channel
  with an event on, "Live: name"; the guild menu has Create Event (Create Events, or a voice channel
  you may hold one in). `events/EventsDialog.jsx`: one dialog, the same size whatever it shows
  (900 × 700 at most), with three tabs, Month (first), Week and Events (the tab, month and day are kept in `GuildSidebar`
  while the editor is open; it always opens on the calendar, on today), and the list (`EventCard`: cover, when and "Starts
  in 3 hours" / "Happening now", repeat, place, "3 of 10 going · 1 maybe · 2 on the waitlist"
  (`rsvpSummary`), RSVP, Start/End, the
  menu: edit, copy link, cancel) and one occurrence (`occurrenceView`: its own date, name and
  place; info, a repeating one's next five dates to switch between (`NextDates`), and an
  RSVPs tab with who answered what (going, the waitlist in order, maybe, can't go); one that
  took place (`pastView`) is greyed, "Ended", with how many were interested and a button to the next date). On a repeating event Edit and Cancel ask
  which dates (`events/ScopeDialog.jsx`: this event, this and following, all), and Copy Link is
  two: to this date, to the series. `events/EventEditor.jsx` (`scope`): this event alone is a
  short form (`OccurrenceEditor`: times, topic, place somewhere else, description); this and
  following is the whole editor starting from that date's values. Its three steps are Discord's (where: a voice
  channel you may hold one in, or somewhere else; info: topic, start, end, repeats from
  `repeatChoices` of the start day, description, Limit how many can go, cover; review: the card); the steps along the
  top are buttons, going to that step like Next (stopping at an earlier one with something
  missing). `?event=<id>` (and `&on=<date>`) on a
  guild URL opens it (links, notifications; `eventLink`, kept through the redirect to the last
  channel): the dialog asks the server which occurrence the date is (a cancelled date or one that
  isn't its own opens the next, saying so; one that took place, even of an event gone since,
  opens that record); an event link gets a card (`events/EventEmbed.jsx`, that date's), in place of the page preview of the
  link (`utils/linkPreviews.js` `drawnByApp`, as for invites). In DMs and group DMs it loads
  like invite cards (see Invite embeds): at once unless Settings → Privacy's "Show guild
  invites and events in DMs and group DMs straight away" is off, then after a tap on Show,
  since asking (`GET /guild-events/:id`) tells the server which event an encrypted message held.
- **Calendar** (`events/EventCalendar.jsx`, `utils/eventCalendar.js`): a month on six weeks from
  Monday, each event on the day it starts (on this device), with every occurrence of a
  repeating one: `occurrencesBetween` (`utils/eventRecurrence.js`) is a copy of the server's
  stepping on the event's time zone's wall clock (keep the two alike), the current occurrence
  at its own, perhaps moved, time and the rule's after it (before `until`), with the series'
  `duration`, moved, renamed or left out as `occurrences` say; past days add what took place
  (`hooks/useEventHistory.js`, a month at a time as they're shown), greyed. A day
  shows up to three events (emoji, always shown, and name; the time is in its title and the
  day's list; a click opens that occurrence), then "+N more"; clicking
  a day picks it and lists its events beside the month (under it when the dialog is narrower
  than 620 px, where the squares show each event's emoji, or a dot, instead of names: a container query). Making an
  event on the calendar: the + on a day under the pointer (or the chosen one), or Create Event
  under the day's list, both only on today and later and for those who may make events; the
  editor starts that day at 18:00 (`startOnDay`; the next whole hour if that's sooner than it
  allows). The Events tab keeps its own Create Event. Styles in
  `assets/css/events.css`; times through `formatEventTime` (`utils/dateFormat.js`).
- **Week** (`events/EventWeek.jsx`, `weekBlocks` in `utils/eventCalendar.js`; added 2026-10-09,
  as Guilded's calendar had one): the week (Monday first) of the chosen day, so Month and Week
  stay on the same dates. All-day events are bars along the top; the others are blocks on a
  24-hour grid (44 px an hour) that scrolls inside the dialog under the days, opening at 08:00
  (or the week's earliest event). A block runs from start to end (an hour without an end, at
  least half an hour tall); one past midnight is a block on each day it covers (also one begun
  the week before); overlapping ones share the day side by side (lanes per group of overlaps),
  with an 8 px strip on the right always clear so an hour that has an event can still be
  clicked. A click on an hour still to come makes an event starting then (`startAtHour`; the
  next whole hour if that's sooner than the editor allows), for those who may make events. A
  red line marks now on today. On a phone the columns are about 43 px: the blocks show the
  emoji and the start of the name, no times.
- **Not done yet**: a day view, events spanning days drawn as one bar across them (they're a bar on each day), calendar channels, telling
  someone they've come off the waitlist, inviting people to an event (Guilded's Invited),
  reminders before an event, a single date's
  own cover, channel, emoji or colour (only its times, topic, description and place), bots
  seeing single dates (Discord's exceptions API), event invite links that also invite into the
  guild, and stage channels.

## Levels

Guilded's XP (built 2026-10-07): members earn XP in a guild for what they do there, and every
`xpPerLevel` XP is a level. Not end-to-end encrypted, like the rest of a guild.
- **Settings** (`guilds.levels`, JSON; null = the defaults in `server/guildLevels.js`
  `DEFAULT_SETTINGS`), changed with Manage Guild (Guild Settings → Levels,
  `guild/LevelSettings.jsx`; `PATCH /guilds/:id/levels` with any of them), sent to everyone in
  the layout as `levels`: `enabled` (off by default since 2026-10-07, so a guild turns levels
  on; off, nothing earns XP and the app hides levels, but what people have is kept; a guild
  that has saved its settings keeps the `enabled` it saved), `xpPerLevel` (1–1,000,000, default 100; at **1 the app
  never mentions XP**: settings, card and leaderboard talk of levels only), `xpName`,
  `levelName`, `levelShort` (32, 32, 12 characters; empty = the app's own translated "XP",
  "Level", "lvl"), `showInMemberList` (the badge), `messageCooldown` (0–3600 s, default 60) and
  `sources`, each `{ enabled, xp }` (0–1,000,000). Sources, on by default: `message` (sending
  one, once per cooldown), `replyReceived` (someone else replies to yours; from the same person
  once per cooldown, as are `mentionReceived`, `threadCreated` and `documentCreated`: a cooldown
  of 0 lifts that too), `reactionReceived`
  (someone else reacts to yours, once per person and message; poll votes don't count); off by
  default: `mentionReceived` (named with `<@id>` by someone else, up to 50 a message),
  `reactionGiven` (once per message), `threadCreated`, `documentCreated`, `taskCompleted` (once
  per task, whoever completes it again), `voiceMinute` (each minute in a voice channel with at
  least one other person who isn't a bot, not self-deafened; a minute timer over `voice.js`'s
  states). Changes are in the audit log (`levels_update`, what changed).
- **Earning** (`award`, after the action's own transaction; never throws): only members who
  aren't bots (webhooks have no user); bots' replies, mentions and reactions give nobody XP.
  Once-only awards are keys in `guild_xp_awards` (kept 90 days, pruned hourly), so taking a
  reaction back and adding it again earns nothing. Hooks: `createMessage` (`awardMessage`),
  `addReaction` (`awardReaction`), `startThread`, creating a document, completing a task.
- **XP** is `guild_member_xp` (guild, user, `xp` up to 10^12, `message_xp_at` for the
  cooldown). It's kept when someone leaves (theirs again if they rejoin), deleted with the
  guild or the account. The member list (`GET /guilds/:id/members`, `guild_member_add`) has each
  member's `xp`. A change of level, and any change by hand, is sent to the guild as
  `guild_member_xp { guildId, userId, xp, level, previousLevel }`.
- **Manage Levels** sets or adds to anyone's XP or level (no rank check; meant for bots):
  `PATCH /guilds/:id/levels/members/:userId` with one of `{ xp }`, `{ level }` (puts them at
  the level's start), `{ addXp }`, `{ addLevels }` (below 0 takes away; never under 0). Logged
  as `member_xp_update { before, after }`. Anyone in the guild reads `GET
  /guilds/:id/levels/members/:userId` (`{ user_id, xp, level, rank }`; ties share a rank, null
  with no XP) and the leaderboard, `GET /guilds/:id/levels/members?limit&offset` (members with
  XP, most first, with names and pictures).
- **Client** (`utils/levels.js`): the member list shows a member's level under their name
  ("12 lvl", "1.5k lvl": `compactNumber`; not at level 0, nor with `showInMemberList` off);
  their card (`guild/MemberLevel.jsx`) shows level, rank and progress to the next, and with
  Manage Levels a Change form (Set / Add, Level / XP). The guild menus (rail and header) have
  Leaderboard (`guild/LeaderboardDialog.jsx`) while levels are on. Styles in `guilds.css`.
- **Bots** get the same through the bot API (see Levels in `docs/bots.md`).
- **Not done yet:** level-up messages in a channel, roles given at a level, XP multipliers per
  role or channel, excluding channels, resetting everyone's XP at once, and a curve (levels
  needing more XP as they go: it's linear).

## Guild search

Server-side search of a guild's messages, like Discord's (guilds aren't encrypted, so the server
can; DMs and group DMs can't be searched this way).
- **Index** (`db.js`, `server/searchText.js`): an FTS5 table `guild_messages_fts` (rowid = the
  message id, `unicode61` with diacritics removed) holds each message's words (`searchText`:
  the text without mention ids, attachments by name (never their key-carrying links, GIFs
  left out), custom emoji by name, a poll's question and answers, a webhook's embeds and file
  names), and `guild_messages.search_has` its `has:` bits (`searchHas`: link, embed, file,
  image, video, sound, poll; uploads by the `t=` type in their fragment, GIFs count as images).
  **Anything that writes a guild message's content, embeds or attachments calls
  `db.indexGuildMessage(id)` inside its transaction** (sending, editing, webhooks); a trigger
  removes a deleted message's words. Migration 4 indexed the messages from before.
- **API** (`routes/guildSearch.js`): `GET /guilds/:id/messages/search` with Discord's
  parameters: `content` (every word matches a word starting with it, `"quoted"` an exact phrase;
  something with no letters or digits, like an emoji, is looked for in the text as typed),
  `author_id` and `channel_id` (any of them; comma separated or repeated), `has` and `mentions`
  (user ids written in the text as `<@id>`; all of them), `before_time` / `after_time` (unix
  seconds: sent before the one, at or after the other), `sort_order` (desc/asc), `offset`
  (pages of 25, up to 5000). Returns `{ total_results, messages }` (channel message rows).
  Only text and voice channels the caller can view are searched; non-members get 404.
- **Client:** `guild/GuildSearch.jsx` (its box and results are `MessageSearch.jsx`, shared with
  the device's search of DMs: Search in encrypted chats in docs/messages.md), at the end of the channel header (on a phone a button that
  opens it full screen). `utils/searchQuery.js` parses the box (`from:user`, `mentions:user`
  by username or unique display name, `in:channel`, `has:thing`, quoted values with spaces,
  `before:date` / `after:date`) into those parameters and reports unknown names and dates
  instead of searching; it also gives the suggestions (the six filters in an empty box, then
  members, channels, `has:` values or dates;
  arrows, Tab or Enter pick; Enter searches once the word is complete). Results float under
  the box like the pinned list (Newest/Oldest, Load more) and stay open after Jump on a computer.
  Jump (`GuildView`) opens the message's channel and passes `ChatPane` a `jumpTo` once
  `useChannel`'s `loadedChannelId` is that channel; `ChatPane` then loads older pages until
  it's there, as the pinned list's Jump does.
- **Dates** (`before:`, `after:`, as Discord's): the day named is left out (`before:2026-10-20`
  is up to the end of the 19th, `after:` from the start of the 21st), days on the searcher's
  own clock. Dates are typed as Settings → Date & time shows them (`dateFormat.js`
  `parseDate`; `2026-10-20` always works) or picked from a calendar that opens under the box
  once `before:` or `after:` is typed (`SearchDatePicker.jsx`, Monday first as the events
  calendar, on today or the typed date): up/down move a week, left/right a day (with nothing
  typed yet), the month arrows a month; a click, Tab or Enter writes the day (as dates are
  shown, `searchQuery.js` `dateInsert`), and Enter searches once the typed date is the one
  shown. Something typed that isn't a date is searched and reported, not replaced. The client sends the days' starts as `before_time` /
  `after_time`; several of one keep the strictest.
- **Not done yet:** `during:`, `pinned:`, author type (webhooks), a
  "most relevant" order. DMs and group DMs are searched on the device instead (Search in
  encrypted chats in docs/messages.md).

## Webhooks (Discord's API)

A webhook posts into one text or voice channel (its chat) from anywhere, with its own name and picture, like
Discord's; **the API is Discord's** (`server/routes/webhooks.js`), so anything that posts to a
Discord webhook URL works with ours by changing the URL's start: `https://voicaw.com/api/webhooks/
<id>/<token>` (also `/api/v6`–`/api/v10/...`, and `api.voicaw.com`). Not end-to-end encrypted,
like the rest of a guild.
- **Table** `guild_webhooks` (guild, channel, name, avatar id, token: 68 random characters,
  stored as Discord does since the URL can be copied again; creator). Deleting a channel deletes
  its webhooks. Messages are `guild_messages` with `sender_id` 0 (no user; `MESSAGE_SELECT`
  LEFT JOINs users and uses `webhook_name` as `sender_username`), `webhook_id`, and the name
  and picture **as sent** (`webhook_name`, `webhook_avatar`: our picture's URL or the post's
  `avatar_url`), plus `embeds` and `attachments` (JSON, Discord's shapes), `flags` and
  `edited_at`. Old pictures are never deleted, so old messages keep theirs. A reply to one gets
  that message's name and picture (`parent_username`, `parent_webhook_id`,
  `parent_webhook_avatar`), which its reply snippet shows. A message's name or picture opens
  the webhook's card (`WebhookCard`, see Profiles in `docs/client.md`). Anyone can block a
  webhook for themselves (its messages collapsed, no pushes; see Blocking webhooks in
  `docs/client.md`).
- **With the token** (no login): `POST` executes (JSON, a form, or multipart with
  `payload_json` and `files[n]`; `?wait=true` returns Discord's message object, else 204;
  `thread_id` is refused), `GET/PATCH/DELETE` the webhook (name, avatar as a data URI), and
  `GET/PATCH/DELETE .../messages/:id` for its own messages (PATCH: content, embeds, flags,
  `attachments` to keep, new files). Discord's checks and errors (`{ message, code, errors }`:
  10015 unknown, 50027 bad token, 50006 empty, 50035 invalid form body with the field's path,
  40005 too large, 50109 bad JSON), embed limits (10 embeds, 6000 characters, title 256,
  description 4096, 25 fields...), `attachment://<name>` in embeds, our own `icon_size` on an
  embed's author and footer (12–128 px, whole; the default 24 and 20 px aren't stored, and it's
  dropped without an `icon_url`; MessageEmbeds sets it inline, 2026-10-27), `allowed_mentions`, flags
  SUPPRESS_EMBEDS and SUPPRESS_NOTIFICATIONS (no pushes). Rate limit 5 per 2 s per webhook
  (429 `{ retry_after }` and `X-RateLimit-*` headers). Like Discord, a webhook may ping
  @everyone, @here and any role (`mentions.js` `allowed`).
- **Files** (up to 10, together up to Settings → Admin's Bot file size limit: `appSettings.js`
  `botUploadLimit`, 25 MB like Discord by default, up to 500; also bots' messages and interaction
  answers, and `attachment_size_limit` in interactions) go to `uploads/webhooks/<uuid>/<name>`, unencrypted;
  images, videos and sounds are served as themselves, anything else as
  `application/octet-stream` (never HTML or SVG). A file sent as `application/octet-stream` (as
  discord.py sends every file) gets its type from its extension, a picture only if sharp reads it
  as that format, so bots' images still show inline. Pictures (data URIs, 8 MB) are processed like
  profile pictures (the middle square, or `avatarCrop`'s) into
  `profile-pics/webhooks/<id>/<avatar>.webp`. The app's JSON parser skips
  `/webhooks` paths; the router has its own (12 MB JSON, forms, raw multipart read with
  `Response.formData()`).
- **Logged in** (Manage Webhooks and View Channel): `POST/GET /channels/:id/webhooks`, `GET
  /guilds/:id/webhooks`, `GET/PATCH/DELETE /webhooks/:id` (PATCH can move it to another text
  or voice channel). Channel settings have a **Webhooks** tab (`guild/ChannelWebhooks.jsx`, for text
  and voice channels; someone with only Manage Webhooks gets just that tab): New Webhook (named "Captain
  Hook", like Discord's), each one's picture (cropped like a profile picture, see Picture
  cropper in `docs/client.md`, and shrunk to 512 px in the browser, since nginx takes 1 MB by
  default; a GIF goes whole with `avatarCrop`, our own field, for the server to cut), name, Copy Webhook URL (built from the app's own API address,
  `utils/webhookUrl.js`), delete.
- **Drawing** (`MessageList`): the webhook's picture and name with an APP tag, no profile card;
  `MessageEmbeds` (colour bar, provider, author, title link, markdown description and fields,
  inline fields three across, image, thumbnail, footer and time) and `MessageFiles` (images,
  video, audio inline, else a download box; a file an embed already shows isn't repeated;
  images open in the image viewer with the message's other images, and stay links, so a
  Ctrl or middle click opens a new tab).
  Links open without a referrer; images in embeds and an `avatar_url` override come **straight
  from other sites** (no referrer), so those sites see readers' IP addresses, as with other
  sites' images in messages. A webhook's messages group only with the same webhook under the
  same name and picture.
- **Not done:** Discord's Slack- and GitHub-compatible endpoints (`/slack`, `/github`),
  components (buttons), polls, threads/forums, and `tts`.

## History imports

Old chat history from an exported archive, put into a guild's channels (built 2026-11-17). The
first format read is DiscordChatExporter's JSON (one file per channel, its `--media` folder for
files); others can be added as adapters on the client.
- **Who:** the owner or anyone with Administrator (no permission of its own: `USE_SOUNDBOARD`
  took the last bit), while Settings → Admin's **History imports** is on (`historyImports`,
  `appSettings.js`, on by default; `/api/config` says so, and the tab hides when it's off).
- **Reading** happens in the browser (`client/src/services/historyImport/`): `archive.js` takes
  picked `.json` files, a picked folder (`webkitRelativePath`) or a `.zip`, read in place (its
  directory from the end of the file, each entry sliced out and inflated with
  `DecompressionStream`, Zip64 too; `utils/zip.js`, shared with the EPUB reader), so a multi-GB
  export is never in memory at once.
  `discordChatExporter.js` makes one channel's file into the import's own shape: its content is
  already plain text, so `@Nickname` (with the people in `mentions`) becomes `<@archiveId>` and
  `:name:` (in `inlineEmojis`) `<:name:archiveId>`; replies; edits; pins; bots' answers to
  commands (who ran them as `interaction`); forwards in our own forward format; the archive's
  reactions with who reacted; stickers and attachments as files from the media folder or "not
  included" (the old CDN is never loaded by readers: its links expire, and loading them would show
  readers' IP addresses to Discord); bots' rich embeds as text only (links' previews aren't kept: the server makes its
  own, one at a time, if link previews are on). Polls aren't in these exports: the poll's own
  message is empty and gets its question from the "poll ended" message (type 46), which
  becomes a line of text with the winner. System messages (joins, pins, boosts, calls) are
  left out. Threads arrive as channels of their own and are imported as channels.
- **Linked files** (built 2026-11-19): without `--media`, files, people's pictures, stickers and
  emoji are links to Discord's CDN. The summary counts those it can download and those whose
  links have expired (attachments' links are signed with an `ex` expiry, hex seconds, about a day
  after the export; links with none are from before signing and are dead too; pictures, emoji
  and stickers never expire), and a box (on by default, shown only when there's something to
  download) has the **importer's browser** fetch them (`discordChatExporter.js` `downloadable`:
  https on `cdn.discordapp.com` / `media.discordapp.net` only, since an archive is someone else's
  file; the CDN answers with `Access-Control-Allow-Origin: *`; `runImport.js` `archiveFile`) and
  upload them like media-folder files. Discord sees the importer's IP address (the box says so,
  without naming it); the server never fetches them.
- **Custom emoji** (built 2026-11-19): the reader lists the custom emoji used in messages,
  forwards and reactions (with their pictures: media folder or link), sent with the import
  (`guild_import_emojis`). The mapping step's **Custom emoji** has each become one of this
  guild's emoji (the default when one has the same name), be added to the guild from its picture
  (before any channel is made, through the usual emoji route, so its checks and the 200 limit
  apply; one that fails is set to text and the step stops; "Add all the others"), or stay
  `:name:` as text (the default otherwise). `setMapping` takes `emojis: [{ sourceId, emojiId }]`
  (this guild's only), stored with `mapped = 1`; `addMessages` uses the choice, else the guild's
  emoji of the same name (imports started before this), and a chosen emoji deleted since becomes
  text. Emoji are written into the text as messages arrive: changing a choice later only changes
  messages imported after.
- **Guild Settings → Import** (`guild/GuildImport.jsx`): choose the archive (a summary: its
  guild, channels, messages, how many files it has), then each channel's place (a channel of
  the same name if there is one, else a new one in a category of the archive's category's name,
  or Don't import), what each custom emoji becomes, each author's member (suggested by username or display name; "Keep the
  archive's name"; members who opted out are greyed), then the tag's word (Tag: up to 24
  characters, empty = "Imported", with a preview), then it runs (a progress bar; Stop). Past
  imports: Continue (choose the same archive again: what's in is skipped, its files too, via
  `/known`), Edit authors (who they are, and renaming one, e.g. to "Former member"), Delete
  (asks; deletes its messages, not the channels it made).
- **Server** (`server/guildImports.js`, `routes/guildImports.js`; tables in `db.js` HISTORY
  IMPORTS): `guild_imports` (label, the archive's guild name, status), `guild_import_authors`
  (archive id, name, stored picture, the member `user_id` or null, and `unlinked_user_id`: who
  said "This wasn't me", never shown), `guild_import_unlinks` (who said it in which guild: no
  import there links them again; deleted with the guild or the account), `guild_import_channels` (archive channel → our channel),
  `guild_import_messages` (archive message id → ours: replies, and batches sent again are
  skipped), `guild_import_emojis` (archive emoji → this guild's, or text). Imported messages are `guild_messages` with `import_id`, `import_author_id`, the
  archive's `timestamp`, `sender_id` the member or 0 (as webhooks), read-only `import_reactions`
  (JSON, `{ emoji, count, users: [author row ids] }`), `interaction` `{ name, import_author_id }`.
  `POST /guilds/:id/imports` (authors, channels and emoji; answers `suggested` and `opted_out`),
  `PUT .../:importId/mapping` (label, authors → `userId`/`name`, channels → `channelId`, emoji →
  `emojiId`; moving remaps `sender_id`), `POST .../messages` (up to 500, oldest first, under 1 MB: written straight
  in one transaction each, `indexGuildMessage` per message; **no** pushes, mention rows (pings),
  XP, unread or live message events; mentions become members' `<@id>` or `@name`, custom emoji
  the guild's chosen one or `:name:`), `POST .../known`, `POST .../files` (a signed PUT straight
  to the object store, `uploads/imports/<import>/<id>/<name>`, typed by its extension as
  webhooks' files, registered so it's deleted unless a message links it within a day; 90 MB at
  most, since the object store's nginx takes 100 MB a request and the API's 26, and never over
  Settings → Admin's File size limit; 100,000 files an import; refused once it's finished), `PUT
  .../authors/:id/avatar` (the archive's picture, made a profile picture in `profile-pics/
  imports/`), `POST .../finish`, `DELETE`. Every change sends `guild_history_changed` to the
  channel's viewers, whose apps load it again. Audit log: `import_create`, `import_mapping`,
  `import_finish`, `import_delete`. Deleting the guild deletes its imports; deleting an account
  unlinks it everywhere.
- **Drawing** (`ImportedMessage.jsx`; `MessageSelect`/`withReactions` add `imported`: label,
  archive guild and channel, importer, date, author name/picture/mapped): an outlined tag after
  the name with an archive icon and the import's word, never the solid APP/BOT one; on hover,
  focus or a tap, a note the app writes whatever the word: where from, who imported it and when,
  that Voicaw can't confirm who wrote it, and for a linked member that the importer linked them.
  So no label ("Verified") can hide that it's imported. A linked author shows as the member
  with "as <archive name>" when it differs; an unlinked one by the archive's name and picture
  (or an initial), whose card says it's not an account. Archive reactions are read-only chips
  (names on hover); people can still react. Imported messages can't be edited (server and
  menus), group only with the same archive author, and never count as unread or as a channel's
  latest (unread counts, the New divider, the inbox, recent chats, bots' `last_message_id`).
- **The person linked:** "This wasn't me" in their own imported message's menus, and Settings →
  Privacy → **Imported messages** (each guild's links with Unlink, Unlink me from all, and
  "Don't let imports link me": the preference `importOptOut`, off by default, which mapping
  refuses). Unlinked, they show exactly as an author nobody linked, and no import of that guild
  can link them again (`guild_import_unlinks`, guild and person; the importer's picker lists
  them as not linkable; security audit, 2026-11-19). They aren't told when they're linked:
  there's nowhere to say it yet (the inbox is worked out from messages).
- **Order:** guild history is now paged by `(timestamp, id)`, not id (see Message list in
  `docs/messages.md`).
- `e2e/history-import.mjs` checks it in a browser.
