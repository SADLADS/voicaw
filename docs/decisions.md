# Decisions, plans and known issues

Why Voicaw is the way it is: one entry per feature or choice, dated, saying what the user
decided (and what was considered and dropped). Moved out of `CLAUDE.md` on 2026-11-27 so it
isn't read on every step of every chat; `CLAUDE.md` keeps the few rules almost every change
touches. Read the entries for the area you're working on before changing it, and add or update
one here (dated) whenever the user decides something. Section names mentioned here ("see
Guilds", "see Polls"...) are headings in the other `docs/` files.

- **Group DMs** (built 2026-09-30, see `docs/group-dms.md`): removed members don't read new messages and
  new members don't read old ones: per-group epoch keys, renewed after every membership change,
  each member getting a copy wrapped for them (ECDH + HKDF; WebCrypto has no HPKE); membership
  changes signed with identity keys. Re-added members see the times they were in, not the gap.
  Group names are encrypted too (2026-10-02), always under the latest epoch: every new epoch
  carries the renamer's signed name, and an add always comes with its epoch so the person added
  can read it; group keys are kept on the device (IndexedDB) for notifications.
  Group messages, edits and reactions are signed inside the encryption; DMs deliberately
  aren't (two people, so no one else could have written it; stays deniable). Since 2026-11-19
  (security audit; the user chose it, knowing older apps can't read new messages until updated)
  DM and group message text carries a sender's header inside the encryption (DMs `v2.`, groups
  `v3.`: random id, time, reply, edited message), checked by readers, so the server can't replay
  or move messages unnoticed (Message headers in `docs/auth-and-encryption.md`). Don't change identity keys or the safety-number derivation
  casually: every contact would get a "key changed" warning. The server delivering the web app's code stays the
  unfixable gap until native apps.
- **Guilds aren't encrypted** (decided 2026-09-29): encrypted channels inside guilds were
  considered and dropped (who may add members to one, when roles are server-controlled, had no
  good answer). Encryption is for DMs and group DMs.
- **Voice** (decided 2026-09-29): a self-hosted LiveKit SFU (setup in `README.md`), not
  peer-to-peer mesh, so channels scale past a handful of people. The API only checks permissions
  and hands out short-lived LiveKit tokens. Guild voice isn't end-to-end encrypted (like guild
  text). DM calls are (LiveKit's E2EE with a per-call key sent inside the DM encryption), screen
  sharing in them too (2026-10-08: everyone in a call may share; a 1:1 call opens the other's
  stream on its own, a group call waits for Watch Stream). The microphone
  path is a Web Audio chain (capture with echo cancellation → input volume → noise
  suppression → gate → published track). Krisp needs LiveKit Cloud or a licence, so it's out:
  noise suppression is RNNoise by default and DeepFilterNet as Strong (decided 2026-10-01),
  both running on the device. Who's talking (the green ring) is measured on the device from
  the audio itself (`voice/speaking.js`, 2026-10-05), not LiveKit's active speakers, which lag
  by half a second. Cameras (2026-10-05): with Video in voice channels (the same
  permission as screen sharing, as in Discord), always in DM and group calls (encrypted like
  the audio); a camera is downloaded only while a tile shows it, at that tile's size
  (simulcast). Hearing a voice channel needs Listen (2026-10-05; everyone has it
  by default), enforced by LiveKit like Speak. Stream quality (2026-10-07): the sharer picks
  resolution and frame rate before going live (Discord's choices, no paid tier); global admins
  can cap both, kept by the client only (LiveKit can't cap a track's bitrate). Screen shares keep
  LiveKit's simulcast (a half-size copy); viewers choosing it isn't built yet.
- **Android app** (built 2026-10-03, see `docs/desktop-and-site.md`): a Capacitor wrapper of the
  client, native (Java) only for notifications, ringing and the ongoing call. Closed-app pushes
  go through Firebase Cloud Messaging (Google; the only reliable way to wake an Android app,
  chosen over UnifiedPush and a permanent websocket), each encrypted for the phone, since FCM
  doesn't encrypt to the device. Previews are decrypted by the app's own page code in a hidden
  WebView (`notify.html`), not a native port of the crypto, so keys never leave the page's
  storage and there's one implementation. Since 2026-10-06 distributed through Google Play's
  closed test (voicaw.com has a form to ask to join, which admins see in Settings → Admin; see
  Info site in `docs/desktop-and-site.md`). Before that, as a signed APK from updates.voicaw.com
  (2026-10-03), which updates itself from there, downloading only when asked (2026-10-04; the
  `play` build flavour never does, as Play requires), still published there for those copies.
  Open to everyone on Play after the closed test (12 testers for 14 days; the privacy policy,
  terms and account-deletion page are on voicaw.com, and blocking, reports and suspensions in
  the app, 2026-10-05).
- **Bots** (built 2026-10-03, see `docs/bots.md`): Discord's API, library-compatible (discord.js
  and discord.py work with URL changes), guilds (never in people's DMs, group DMs or calls: they're
  end-to-end encrypted, and bots have no keys; bot DMs, 2026-10-06, are their own unencrypted
  kind, see Bot DMs in `docs/bots.md`), no privileged intents, anyone can make
  applications. Guild actions are functions shared by the app's routes and the bot API (they
  throw `ActionError`): change a rule there and bots follow it; don't re-implement one in
  `botApi.js`. Ids stay ours (not snowflakes), except @everyone (the guild's id) and categories
  (offset by 2^40). Commands and components (same day): buttons, selects and forms, slash and
  context-menu commands, interactions over the gateway only (no outgoing requests to bots'
  URLs), ephemeral replies kept only in memory and the person's open app, as Discord does.
  Voice (2026-10-05): bots join with LiveKit's SDKs and a token from the bot API, audio only;
  hearing is its own permission, Listen (people have it through @everyone, which never gives it
  to a bot; LiveKit enforces it), and listening bots show an ear. A Discord-compatible voice
  bridge was deferred (big: voice websocket, UDP, re-encoding, maybe Discord's DAVE).
  List channels (2026-12-09, see List channels' tasks in `docs/bots.md`): the user chose to show
  them to bots as a channel type of our own (`1000`, which Discord's libraries skip) rather than
  hiding them and making bots know the ids, and to let bots work with tasks and comments only:
  making, changing and deleting list channels stays in the app. Task events come with the Guilds
  intent; slash-command options and channel selects offer list channels only when their
  `channel_types` names 1000, so existing bots never get a type they don't know.
  Document channels (2026-12-09, see Document channels' documents in `docs/bots.md`): the user
  asked for document channels in the bot API. Built like list channels (type `1001`, documents and
  their reactions under `/channels/:id/documents`, the channels themselves only in the app, offered
  to commands only when `channel_types` names 1001). Chosen while building it, not yet confirmed
  by the user: replies go through the ordinary message routes with `document_id` (so libraries'
  reply, edit, delete and react work) rather than routes of their own, which also means replies
  now reach bots as `MESSAGE_CREATE`/`UPDATE`; a bot's edit is the app's whole-document save
  (editing live, what people sent is saved first and then they load the bot's version; the
  last moment of typing still on its way is dropped, with a notice) rather
  than steps in the live session; and `version` is optional for bots (last save wins without it).
  Dropped: bots taking part in live editing (steps, carets). The user then asked (same day) for
  an upload route for document images (`POST /channels/:id/documents/attachments`), so bots don't
  have to post an image in a message to get it stored; images only, kept while a document shows
  them, deleted after a day otherwise.
- **Task labels** (built 2026-12-09, see Labels under List channels in `docs/guilds.md`): asked
  for as "custom categories" (a name and colour, one or more per task, shown inline on desktop),
  mocked up first. The user chose the name "Labels", labels per board (not per guild), Edit
  Tasks to create, edit, delete and apply them (no new permission), and on a phone option B:
  chips on a second line with the due date (the others were a dot of colour per label, or
  nothing on the board); and both extras: a label filter in the board's toolbar and labels in
  the bot API and gateway.
- **Login with Voicaw** (built 2026-10-06, see `docs/bots.md`): Discord's OAuth2 code grant for
  applications' websites (first for slotto, a Discord games site being moved over), so sites
  only change URLs. Only `identify` (id, username, display name, picture); tokens and secrets
  stored as hashes; people remove sites in Settings → Authorised apps.
- **Bot DMs** (built 2026-10-06, see `docs/bots.md`; first for slotto's game reminders, a
  Discord games site being moved over): a bot and one person it shares a guild with, as
  Discord's DM channels, deliberately NOT end-to-end encrypted (bots have no keys) and kept
  apart from people's encrypted DMs; said so on every one and in the privacy policy. People
  can block bots, turn bot DMs off (Settings → Content, on by default) and delete a
  conversation for both sides.
- **Voice channels' chat** (built 2026-10-06, see `docs/guilds.md`): as in Discord, every voice
  channel is also a permanent chat for anyone who can see it, in the call or not (not only
  those connected); a side panel toggled from the header (`?chat=1`), no threads.
- **Voice channel settings and regions** (built 2026-10-07, see Channel settings and Voice
  regions in `docs/voice-and-calls.md`): after "low quality" reports (LiveKit's default was
  48 kbps), voice channels have Discord's bitrate (8–384 kbps, default 64), user limit and
  region. Global admins add regions (more LiveKit servers, a flag and a name; secrets in the
  database, never shown again) in Settings → Admin; `.env`'s LiveKit is the built-in "Main".
  Automatic means the admin's default region (decided: not Discord's nearest-to-first-joiner),
  calls use the default too. A channel moving region makes its people's apps rejoin there.
- **Link previews** (built 2026-10-05, see Link previews in `docs/messages.md`): guilds' page
  previews are fetched by the server (`safeFetch.js`: public addresses only); encrypted
  chats never send links to the server: there links straight to a picture or video show it,
  loaded by the reader, and since 2026-10-07 the sender's desktop or Android app makes page
  previews itself (as Signal does; the site sees the sender's IP address) and sends them
  encrypted beside the message, bound to it (and signed in groups). The web app can't (browsers
  can't read other sites' pages) and deliberately doesn't ask the server instead. Pictures load
  from the sites (not proxied); Settings → Privacy can hold them back (on by default), Settings →
  Admin can stop the server's fetching.
- **Events** (built 2026-10-05, see Events in `docs/guilds.md`): Discord's scheduled events
  (Discord has no calendar), in a voice channel or somewhere else, with covers, Interested and
  Discord's repeat rules laid on the creator's time zone's wall clock. Every event starts on its own
  at its time (2026-10-06; Discord's voice events wait for Start), and what's on is listed under
  Calendar in the channel list; ended and cancelled ones are deleted, repeating ones move on.
  Interested on a repeating one (2026-10-20) is for this occurrence or all of them, as Discord's.
  Occurrences (reworked 2026-10-21, as Google's and Outlook's): the series is one row and each
  date is named by its original start (links: `?event=13&on=2026-10-27`; without `on`, the
  series, opening on its next date); any date to come can be moved, renamed, cancelled or
  picked for interest, and Edit/Cancel ask this event / this and following (a new event from
  then on, old links redirected) / all events. What took place is kept a year and shown greyed
  on the calendar (the privacy policy says so). Bots still see only the series. Bots get
  Discord's scheduled-event API and gateway events. A month calendar (2026-10-06) opens from Calendar in
  the channel list, its first tab (Week the second, the list the third), made from the same events (repeats laid out by a client copy of the
  server's stepping); events can be made on a day of it. A Week tab (2026-10-09, as Guilded's) shows the chosen day's week as
  hours, events made by clicking one. All-day events, an emoji and a colour (2026-10-06) are the
  app's own, not in the bot API. RSVPs (2026-10-27, Guilded's: Going / Maybe / Can't go, on
  the interest tables) replaced Interested, which is now going or maybe (bots, pushes and older
  apps still see that); an event may cap how many go, the rest a waitlist worked out in the
  order they said so (nothing stored, nobody told yet when they move up). Guilded's calendar
  channels are planned next, on the same tables.
- **TURN on 443** (built 2026-10-14, see TURN in `docs/voice-and-calls.md`): for networks that
  allow only the web (no UDP 7882, no TCP 7881; Discord's voice fails there too), LiveKit's own
  TURN over TLS on 443, sharing the port with nginx's sites by TLS name (nginx `stream` +
  `ssl_preread`, `server/scripts/turn-443.sh`; the sites moved to 127.0.0.1:8443 with the PROXY
  protocol). Chosen over a second IP. A fallback only: browsers use it when nothing direct works.
- **Watch Together** (built 2026-10-04, see `docs/voice-and-calls.md`): YouTube watch parties in
  guild voice channels, the server keeping the queue and the clock in memory, clients following
  it. YouTube's iframe API script is deliberately not loaded (it would run YouTube's code next to
  the keys): `voice/youtubeEmbed.js` speaks the embed's messages itself. Permissions Queue
  Videos and Control Playback (defaults) and Manage Queue (not). Search (2026-10-06): the server
  asks YouTube's own keyless search endpoint (InnerTube; undocumented, may break: then only
  links work, and the Data API with a key is the fallback), so YouTube never sees who searched.
- **Media servers in Watch Together** (built 2026-10-23, see Media servers in
  `docs/voice-and-calls.md`): a guild's own Jellyfin or Emby, connected in Guild Settings →
  Watch Together with an account's login (only the token kept; administrators refused). The
  user chose: viewers stream straight from the media server (no bandwidth through our host; it
  sees their IP addresses, and the token reaches them, so a restricted account), the media
  server transcodes what browsers can't play (HLS, one transcode per channel), public https
  addresses only (no home-network servers).
- **Open polls** (built 2026-10-06, see Polls in `docs/messages.md`): anyone adds answers, each
  a reaction from whoever added it (not a table: reactions already have the encryption, group
  signing and delivery, and the server still can't tell which messages are polls), so
  encrypted reactions are padded (512 bytes since answers went from 55 to 110 characters,
  2026-11-16; the server still takes older apps' 256 and 64). Its creator, the poll's author or
  a guild moderator removes one nobody else voted for; a new question drops every vote and added
  answer. Polls take 20 answers.
- **The + panel** (built 2026-10-07, see The + panel in `docs/uploads.md`): on phones the
  + button opens Discord's panel (camera, a grid of recent photos, then Photos / Poll / Thread /
  Files); computers keep the menu, which gained Create thread. The grid is the Android app's
  only (web pages can't list a phone's photos) and needs `READ_MEDIA_IMAGES`/`_VIDEO`, which
  Google Play only allows after a declaration (chosen over the system photo picker alone;
  Google accepted it, 2026-10-09). The gallery never
  leaves the phone; only picked files are read by the page.
- **Levels** (built 2026-10-07, see Levels in `docs/guilds.md`): Guilded's XP per guild, off until
  a guild turns it on (decided the same day); the guild (Manage Guild) chooses what earns XP and how much (messages, replies and
  reactions received on by default; mentions, reacting, threads, documents, tasks, voice minutes
  off), XP per level (linear; 1 = levels only, XP never shown), its own names for XP, levels and
  the member list's short badge ("12 lvl"), or turns it off again. Manage Levels (not a default) sets
  or adds to anyone's XP or level, mainly for bots (bot API `/guilds/:id/levels...` and a
  `GUILD_MEMBER_LEVEL_UPDATE` gateway event). Bots never earn XP; XP is kept when someone leaves.
- **Reaction notifications** (built 2026-10-07, see Reaction notifications in `docs/realtime.md`):
  as Discord's, the author is told when someone reacts (Settings → Notifications: everywhere by
  default, DMs and groups only, or never). In encrypted chats the server can't tell a poll vote
  from an emoji and a browser must show every push, so a notification there could be wrong
  ("reacted" for a vote); the user chose none over wrong ones: those go only to the desktop and
  Android apps, which open the reaction and show nothing for a vote. Browsers get guild ones only.
- **Join log** (built 2026-10-07, see Join log in `docs/guilds.md`): Discord's join messages in
  a text channel the guild picks (off by default), plain "X joined the guild.", and leaves too
  if the guild ticks it. Kicks and bans read "left" like leaving, so the channel doesn't show
  moderation (the audit log does). Bots see it as `system_channel_id` (read only) and type 7.
- **Desktop splash and installer** (built 2026-10-08, see Splash window and Windows installer in
  `docs/desktop-and-site.md`): Discord-like, not a copy. The app starts in a splash window that
  installs any update before opening (the user chose this over updating only in the background;
  "Start anyway" after 10 s), and the Windows installer is restyled to match (NSIS, since
  electron-updater doesn't do Squirrel).
- **Big files** (built 2026-10-08, see Big files in `docs/uploads.md`): attachments up to
  500 MB everywhere (was 100), Settings → Admin's File size limit (500/250/100/50/25 MB). No file
  is ever whole in the page: every file is sent chunked (`v=2`, videos' format), encrypted part
  by part as an S3 multipart upload (each request under nginx's 100M), and big ones are saved
  as they're decrypted (service worker download, the desktop app's Save dialog, Android's
  Downloads). The user chose: no resuming after a reload (failed parts retry while open), no
  per-account storage quota for now. Bots keep Discord's 25 MB by default (Settings → Admin's Bot
  file size limit raises it, 2026-10-16). No re-encoding of videos.
- **Voice messages** (built 2026-10-09, see Voice messages in `docs/uploads.md`): as Discord's.
  Phones hold the mic in Send's place (empty box only; slide left cancels, up locks), computers
  start one from the + menu (Discord's desktop can't record; ours can, with Stop to listen first).
  An ordinary encrypted attachment sent as its own message, with `vm=1`, its length and a
  64-byte waveform in the URL fragment (inside the encryption in DMs and groups), so the server
  needed no change but guild pushes' wording. Can't be edited. Up to 20 minutes, recorded with the
  browser's own noise suppression, not the call chain. Bots see a guild one as a plain link in
  the content (no Discord voice-message flags yet).
- **Two-factor** (built 2026-10-09, see Two-factor authentication in `docs/auth-and-encryption.md`):
  optional (off by default), authenticator-app codes (TOTP) and ten backup codes, as Discord's.
  With it on, a password alone gets no session and no key backup, and recovery-code resets need a
  code too. No SMS or email codes (the app has neither). Turning it on needs the password and a
  code; an admin on the host can turn it off for someone who lost everything (`npm run admin`).
- **Group pictures** (built 2026-10-09, see Group pictures in `docs/group-dms.md`): any member
  sets one, cropped like a profile picture, end-to-end encrypted like the name: cut and shrunk on
  the device (256 px WebP, GIFs become still), encrypted with its own key, which rides in the
  group's signed name record (so it follows the name into every epoch). The name record grew
  to 768 bytes for it, so group pushes keep 1450 characters for the message (was 1800).
- **Edit history** (built 2026-10-09, see Edit history in `docs/messages.md`): every edited
  message keeps its earlier versions, for everyone who can see it (DMs and groups as the
  ciphertext they were; guilds plain); deleting the message deletes them. People's edits only:
  bots' and webhooks' aren't kept. Editing no longer takes text back (the privacy policy says so).
- **Search in encrypted chats** (built 2026-10-09, see Search in encrypted chats in
  `docs/messages.md`): DMs, group DMs and notes are searched on the device, in guild search's box
  (no `in:`). Light on memory: an AES-GCM-encrypted copy of each searched chat in IndexedDB
  (segments of ~200 messages; the key is non-extractable and made on the device), read a few
  segments at a time; edits and deletes found by asking the server for per-range counts (never
  which messages matched). Settings → Privacy can keep no copy (each search then reads the
  whole history again); logging out deletes it.
- **Offline copy** (built 2026-10-14, see Offline copy in `docs/messages.md`): DMs, group DMs
  and notes the device has shown are kept on it (decrypted text and reactions, re-encrypted under
  a non-extractable device key, as the search copy), plus the lists the app needs (profile, DM
  list, groups...), so they can be read without a connection. The user chose: on by default,
  only the encrypted chats (no guild channels or bot DMs), text only, read-only (nothing queued
  to send). Online nothing changes but the saving; the copy is only read when the server can't be
  reached (offline mode when the app starts that way). Settings → Privacy → Storage on this
  device shows sizes, turns it off, clears it; logging out deletes it with everything else the
  account kept here (not contact pins, which warn of changed keys).
- **Rich Presence** (built 2026-10-09, see Rich Presence in `docs/desktop-and-site.md` and
  Activities in `docs/realtime.md`): the desktop app listens on Discord's local `discord-ipc-N`
  socket, so games' "Playing X" reaches Voicaw unchanged (a Discord started first keeps them).
  Never asks Discord (the user's choice): names and pictures come from Steam's local files and
  the program itself; games' own per-moment pictures (Discord asset keys) aren't shown, but a
  picture given as a web address (Feishin's Navidrome album covers) is downloaded by the
  player's app and shared as the small copy (never the address). A 128 px
  copy of the picture goes to the server; activities live in its memory only (but games' names
  and times, for full profiles' Activity, 2026-10-13). Shown in the
  member list (unlike custom statuses), the DM list, Friends and profile cards; "Share what I'm
  playing" in Settings → Desktop App, on by default. Bots' own activities show too. Sharing a
  screen in a guild voice channel shows "Streaming in #channel" (before games) to those who can
  see that channel only, from voice states, never for calls (2026-10-09).
- **In-game overlay** (built 2026-10-19, see In-game overlay in `docs/desktop-and-site.md`): as
  Discord's, in the desktop app, on by default (Settings → Desktop App): while in voice and a
  game runs (a Rich Presence game, or a Steam game found among the running programs), a
  click-through always-on-top window over the game shows who's there and talking, and
  notifications; its shortcut (default Ctrl+Shift+O, not Discord's Shift+\`; only taken while
  it's up) unlocks it for mute, deafen, disconnect, its corner and Open Voicaw. No injection
  into games, so exclusive full screen hides it; no text chat in it.
- **Full profiles and banners** (built 2026-10-13, see Full profiles and Banners in
  `docs/client.md`): Discord's. A card's picture or names open a full profile (a phone skips
  the card: a full-screen sheet, swiped down to close) with tabs About me, Activity, Mutual
  friends, Mutual guilds; the picture opens in the image viewer. Banners are a picture (5:2,
  unencrypted like pictures) or a colour. Activity is the games played over the last 30 days:
  saved on the server (names and times only, 30 days; a month's history was asked for, and it
  has to reach other people's apps), the only activity data that is. Each tab can be hidden (Settings → Privacy, shown by default);
  hiding Activity stops recording it and deletes it. Your own profile is edited in place, and
  replaced Settings' Edit Profile page (Settings, the user menu and `/settings/profile` open it).
  A Message button on others' profiles (2026-12-31, the user asked: it was only in the
  right-click menu).
- **Other servers** (built 2026-10-17, see Other servers in `docs/client.md`): the login screen
  can point the app at another Voicaw server (checked through its `/api/config`), the first step
  towards federation. No server-to-server traffic yet: people only reach others on their own
  server. Data the device keeps across logins (contact pins, volumes) is keyed per server, since
  user ids repeat between servers; changing server forgets the login and reloads. Federation
  plan when it comes: `user@host` addresses, signed server-to-server requests, 1:1 DMs between
  allow-listed servers first, group DMs later.
- **Live document editing** (built 2026-10-23, see Live editing in `docs/guilds.md`): as Google
  Docs, everyone editing a document sees the others' changes, carets and selections as they
  type, and the server saves as they go (no Save; Done closes the editor). ProseMirror's collab
  model with the server as the authority (chosen over a CRDT such as Yjs: no new data format,
  the server checks every step against the schema and writes the markdown itself, which stays
  the stored format), sessions kept in memory. Editing others' documents needs the author's
  "Others can edit" (off by default), on top of Create Documents.
- **Focusing a camera** (built 2026-11-04, see Focusing a camera in `docs/voice-and-calls.md`): the
  user asked for cameras to be treated like streams: a click makes one big, in the stream's
  stage, bar, corner and pop-out, but its volume is the person's, not a separate one. The user
  chose: click focuses and right click or a long press sets the volume on a camera (the rest keep
  click for volume); a stream being watched shrinks into the row still playing; following whoever
  talks is left for later. Local to the device, so no server or privacy change.
- **Soundboards** (built 2026-10-25, see Soundboard in `docs/voice-and-calls.md`): Discord's,
  per guild, unencrypted files like custom emoji, managed with Manage Emoji; playing needs Speak
  and the new Use Soundboard (the last bit `1 << n` can hold: the next permission needs a wider
  scheme). The server only relays a play to everyone in the channel; each app plays the file
  itself, so listeners each choose, per device, whether they hear soundboard sounds and join
  sounds (each member's one sound played when they join one of the guild's voice channels) and
  how loud. 5.2 s at most, kept by the apps (they cut longer files when uploading). Since
  2026-11-10 any guild's sounds play in every guild you're in (the user asked; no paid tier and
  no separate permission, as with custom emoji): the panel lists the others under their names.
- **Guild folders** (built 2026-10-27, see Guild folders in `docs/guilds.md`): Discord's folders
  in the rail, per person and kept on the server with the rail order (so they follow you to
  every device); open or closed is per device, as in Discord. Folder ids are made by the app so
  a new folder saves in the same request as the order.
- **Desktop title bar and inbox** (built 2026-10-28, see Title bar and Inbox in
  `docs/desktop-and-site.md`): Discord's, desktop app only (frameless window; macOS keeps its
  own buttons). The user asked for the inbox to be server-side for DMs and guilds without losing
  privacy: `GET /inbox` works it out from the existing message tables (nothing stored for it)
  and sends each entry as its push's payload, DM and group previews decrypted on the device.
- **Screen share sound on Linux** (built 2026-11-02, see Screen sharing in
  `docs/desktop-and-site.md`): the desktop app shares the whole system's sound minus its own
  (the user's choice, as on Windows; per-program picking was offered and left for later) through
  PipeWire: a virtual microphone with every other program's playback linked into it
  (`pw-cli`/`pw-dump`/`pw-link`, no native module), recorded by the page as the share's sound.
  No PipeWire, no "Share sound".
- **Screen share sound on Windows** (built 2026-12-16, see Screen sharing in
  `docs/desktop-and-site.md`): the user heard their own voice in a friend's stream (both on
  Windows 11, the desktop app, Electron 44.9.3, which already asks Chromium for system sound
  without Chrome's), so the app records the sound itself with Windows' per-process loopback
  through game capture's helper, as Discord does. Sharing a window shares only that program's
  sound (Discord's behaviour; not asked of the user: to go back to "everything but Voicaw" for
  windows too, `screenShare.js` `choose()` would always pick `{ kind: 'screen' }`); a whole
  screen shares everything but Voicaw. Chromium's loopback stays only for Windows before
  build 19041.
- **Game capture** (built 2026-11-10, see Game capture in `docs/desktop-and-site.md`): after a
  friend's Dota 2 stream froze in exclusive full screen (Windows' capture never sees such a game,
  and no Chromium switch changes the capturer), the Windows desktop app captures games from
  inside, as Discord and OBS do. The user chose OBS's graphics hook (GPL v2) over writing our
  own: shipped unmodified and code-signed as OBS releases it (pinned SHA-256; its source attached
  to every release, credited in Settings → About), driven by our own helper
  (`voicaw-capture.exe`, C++). Frames go GPU to GPU through Electron's `sharedTexture` and are
  swapped into the game window's screen share, which stays as the fallback (with the reason).
  Windows desktop app only (the user's choice). Not yet: Vulkan games (OBS's layer would go into
  every Vulkan program), HDR pictures, two-GPU laptops. Untested on Windows when built.
- **Signed desktop updates** (built 2026-11-20, see Signed updates in `docs/desktop-and-site.md`;
  the audit's open medium): the desktop app installs only updates signed with our Ed25519
  release key (`electron/updateSignature.js`), so the update host alone can't ship code to it.
  The user chose: the key made once on the machine that checks attestations and signs Android
  (`~/.voicaw-desktop-update-key/`, never on the update host), one key backed up offline (no
  second trusted key), a bad signature refused as a plain failed update (no new message).
  Losing the key means everyone reinstalls by hand; changing it breaks updates for older apps.
- **Login cookie** (built 2026-11-20, see The login cookie in `docs/auth-and-encryption.md`;
  the audit's L2 follow-up): on the built-in server the login is an HttpOnly cookie the page
  can't read, counted only beside an `X-Voicaw-Session: <sid>` header (CSRF; a mismatch is 409
  `login_changed`, a reload, never a logout); the websocket, on another host, identifies with a
  one-time ticket. The user chose: the desktop app's main process keeps the token and adds it
  itself (the page never sees it), other servers keep Bearer tokens in localStorage. Android's
  WebView never sends the cross-site cookie (found 2026-11-23 from the API's access log, after
  1.3.1-1.3.3 logged out at every start), so the user chose the desktop app's way there too: the
  app's native side keeps the token and makes the page's API requests (`ApiLogin.java`,
  `utils/androidApi.js`; checked in an emulator). Bearer stays accepted (older apps, scripts).
- **Sharing to Voicaw** (built 2026-11-02, see Sharing to Voicaw in `docs/desktop-and-site.md`):
  Android's share sheet lists Voicaw. The user chose Discord's way: a share screen with a
  message box and Send, several chats at once, sent from there without opening them (one
  upload, the same links to each), the chats you last sent to first (`GET /recent-chats`, from
  the message tables, nothing stored). Direct Share (people in Android's own sheet) deferred.
- **Videos in the corner** (built 2026-11-13, see Videos in the corner in `docs/uploads.md`): a
  message's video playing when you leave its chat (or, a setting off by default, scroll it away)
  plays on in the corner, as streams and Watch Together do, with Go to message, Pop out and
  Close; Settings → Appearance → Picture in picture can turn it off. The `<video>` element itself
  moves (in the same task, so it never pauses or reloads); the pop-out shows a `captureStream()`
  copy for the same reason. The user chose: one corner player at a time, first come first
  served (streams and Watch Together no longer stack); YouTube players in messages left out (an
  iframe can't move without restarting, and the user wanted none unless seamless); no native
  always-on-top picture in picture yet; paused videos don't go. Left corners now cover the
  rail and channel list.
- **History imports** (built 2026-11-17, see History imports in `docs/guilds.md`): a guild's
  owner or Administrator (no free permission bit) imports an exported archive
  (DiscordChatExporter's JSON first; read in the browser, zips in place) while Settings → Admin
  allows it. The user chose: merged by date into any channel (so guild history is paged by
  `(timestamp, id)`, see `docs/messages.md`; imported messages are never unread), authors linked
  to members shown as them with "as <archive name>" (they can say "This wasn't me", unlink all in
  Settings → Privacy, or opt out of being linked), media re-uploaded when the export has it
  (else, since 2026-11-19 and as the user asked, downloaded by the importer's browser from the
  export's links while they still work, a box on by default; readers never load the old CDN),
  and the tag's word chosen by the
  importer ("Discord"…, empty = "Imported") so the app itself never names Discord, while the
  tag's look and its note (imported, can't be confirmed) are always the app's. No pings,
  pushes, XP or unread; deleting the import is the undo. Polls, threads and Discord voice
  messages don't come across as such (the exports lack polls; threads become channels).
  Custom emoji (2026-11-19, the user asked for optional mapping): each becomes a guild emoji
  the importer picks (same name by default), is added to the guild from the archive's picture,
  or stays `:name:`.
- **GIF links** (built 2026-11-19, see Link previews in `docs/messages.md`): klipy.com and
  tenor.com GIF pages in guild messages preview as the GIF alone (the link hidden, as Discord
  does), drawn like picker GIFs; Klipy's pages block bots, so the server asks Klipy's API by slug
  with the picker's key.
- **Tracking in pasted links** (built 2026-11-17, see Tracking in pasted links in
  `docs/messages.md`): Settings → Privacy can take tracking parameters out of pasted links (off
  by default, the user's choice), on the device, as one undo step. The user chose the most
  hands-off upkeep: our server downloads AdGuard's URL Tracking filter (GPL-3.0) daily and serves
  it converted (devices never contact AdGuard; it only sees the server), with our own short list
  bundled (not AdGuard's, so no GPL data in the app) for when there's none.
- **Desktop memory and start-up** (2026-11-24, see Memory and start-up in
  `docs/desktop-and-site.md`): the user wanted a lighter, faster desktop app. Rewriting the
  frontend in Rust was dropped for now (an empty Electron window is ~267 MB, ~70% of the
  app's idle memory; branch `rust-client` kept, a start on a Rust/WebAssembly core): the app is
  slimmed inside Electron instead, each change measured with `e2e/desktopmemory.mjs`.
- **EPUB reader** (built 2026-11-26, see EPUB reader in `docs/uploads.md`): books sent as
  attachments open in a full-screen reader in the app, chapters scrolling (the user's choice over
  turning pages), with the cover in the chat, made and redrawn as pixels on the sender's device
  and sent encrypted as the attachment's thumbnail. Our own small reader (not epub.js or
  foliate-js, which run a book's pages as documents): chapters sanitised with DOMPurify into a
  shadow root, every address rewritten so nothing loads from another site, the book's pictures
  as blobs typed by their bytes (SVGs only inline, sanitised). Where a book was left stays on the
  device.
- **PDF reader** (built 2026-11-26, see PDF reader in `docs/uploads.md`): PDFs sent as
  attachments open in a full-screen reader in the app (pages scrolling, page number, zoom, Find,
  Contents), with the first page and the page count in the chat, made on the sender's device and
  sent encrypted (the page as the thumbnail, the count as `pg=`). Mozilla's PDF.js (legacy build,
  for older phones), not the browser's viewer (Android's WebView has none): its worker and data
  files our own, no PDF JavaScript, forms not fillable, attached files never opened, only
  http(s)/mailto links out. The user chose: locked PDFs ask for the password (held in memory
  only), pages stay white (no dark pages), the page count shown. Where a PDF was left stays on
  the device.
- **Category permissions** (built 2026-11-24, see Category permissions in `docs/guilds.md`):
  Discord's copy-and-sync model, not live inheritance (the user agreed): a category has its own
  overrides, copied into its channels (new ones, and synced ones on every change); a channel's
  permissions still come only from its own overrides, so no permission check changed. A synced
  channel dragged into another category silently takes that one's (as Discord; its Permissions
  tab shows Synced / Not synced, with Sync now).
- **Custom emoji** are per guild and unencrypted (like profile pictures). As in Discord, a guild's
  members can use them anywhere, DMs included; unlike Discord, no paid tier is needed for that.
- **Everyone sees everyone** once logged in (the app is for groups who know each other); only
  logged-out visitors, and accounts still waiting for an admin's approval (sign-ups, 2026-10-05),
  must not learn usernames. Pending accounts are hidden from everyone else too. Friends
  (2026-10-07) don't change that: `/dms-list` is still everyone (the app's directory of names
  and keys); friends only decide who the DM list shows.
- **Friends** (built 2026-10-07, see Friends in `docs/client.md`): as Discord's. The DM list shows
  friends and people you have a conversation with; requests by username or from a profile card;
  group DMs are made from friends. DMs don't need friendship (guild members meet there).
  Migration 14 made everyone who had an account then friends with everyone else. Admins get an
  Everyone tab on the Friends page listing every account.
- **Christmas theme's look** (2026-12-03, see Christmas under Themes in `docs/client.md`): the
  first one (October) was called ugly, mostly its colours and the red bird. Mocked up as six
  directions; the user picked "Evergreen": dark (seasonal themes are always dark, so no one is
  flashbanged), pine green with red, gold, green and blue lights. Kept from the mockups: fairy
  lights for unread markers, the typing dots and the New line, baubles for mention counts,
  channel icons in the lights' colours, a glowing online status. The bird keeps its gold and
  wears a Santa hat (a beard was tried and dropped: hat only; a hat curving with the head was
  dropped too, the straight one placed with its band's ends on the head's edge was kept).
  Bauble hooks were dropped: at count size a cap and a loop read as a padlock. Lights twinkle
  slowly, not with reduced motion.
  The New line was redone the same day (the first garland's tile cut off every other dip, its
  lights hung below the wire and the tag sat above it): of a swag, a string laid flat, a sine
  wave and a gift tag, the user picked a gentle sine wave with lights only at its low points,
  ending in the gift tag, and a garland either side of the date.
  The rail's unread lights on a wire looked odd: of lights flipped into the icons, hanging,
  glowing pips, beads and stars, then for the expanded pip the same glass, gold or candy cane,
  the user picked candy cane for every rail pip (unread, hovered and open), stripes not moving,
  and then for channel and thread unread pips too. Tinsel under the headers, snow on the
  message box, a wreath speaking ring and holly on the open channel were mocked up and skipped.
  So was the New line as gift ribbon (satin, with a bow, curling); instead the day separators
  became the same light garland as the New line.
  On 2026-12-04 the glowing online status went: the user found the green glow odd next to the
  plain idle and offline diamonds. Mocked up and passed over: fairy-light diamonds (lit, dim,
  unlit), faceted gem diamonds, and other shapes (baubles, bulbs, stars, little trees, a star,
  moon and ring per status). Status diamonds are plain, as in every other theme.
- **Halloween decorations** (decided 2026-12-04, see Halloween under Themes in `docs/client.md`): the user kept
  Halloween's colours (Pumpkin Patch, over Witching Hour, Blood Moon and Graveyard Fog mocked up
  as alternatives) and chose these decorations, like Christmas's: a bent-tip witch hat on the
  bird, candy-corn pips, open-guild bar and channel unread pills, thin orange drips off the new-messages line and the date
  separators (five and three a side, fewer on phones; not a slime-green drip between sidebar
  sections, which stay plain), bubbling typing
  dots (no cauldron: too big) and a glowing speaking ring. Dropped: a toe-tag "NEW" (read as a
  gift tag), lanterns, bats, a spider, headstones, candles and a moon as dividers, a ghost on
  "Jump to present", cobwebs, a witch-hat owner crown, a bat spinner and bats from pumpkin
  reactions. The same day the user decided the bird never changes colour: `--vc-logo` is the
  bird yellow in every theme (Halloween's pumpkin and Slack's yellow bird went); themes
  decorate it instead.
- **Galaxy theme** (2027-01-01, see Galaxy under Themes in `docs/client.md`): the user asked for a
  theme matching their Fedora desktop, which is their own Galaxy Purple scheme rather than
  Fedora's. Agreed: named "Galaxy", offered to everyone, Dark stays the default; colours only
  (no wallpaper, stars, transparency or font change); a fixed copy that doesn't follow the
  desktop.
- **Call ringing on phones** (2026-12-04, see Ringtone in `docs/desktop-and-site.md` and Call
  notifications in browsers in `docs/realtime.md`): the user asked for calls to ring with
  Voicaw's own tone rather than the phone's default, and to behave close to Discord's. The
  Android app's ringtone is the app's Incoming ring rendered to a file (so the phone and the
  page sound the same), on a new notification channel (Android can't change an existing
  channel's sound). Browsers got Answer/Decline buttons, vibration and the notification taken
  down by open pages once answered elsewhere; a web page can't have its own notification sound
  or keep ringing, on any browser. Not done: `requireInteraction` (a notification held on
  screen would stay after the call was answered elsewhere when no page is open to close it),
  a silent "take it down" web push (browsers must show something for every push; an iPhone
  would sound again).
- **Voice on phones with the screen off** (built 2026-12-04, see Phones with the screen off in
  `docs/voice-and-calls.md`): the user was dropped from voice without warning when their phone
  went to sleep. Most likely an Android browser freezing a page that, muted, neither captures
  nor plays anything, so on Android phone browsers the microphone is now held (never sent) while
  muted or deafened in voice; the cost is the browser's microphone indicator staying on while
  muted. A page the browser threw away rejoins its voice channel on the next load (within 30
  minutes). iPhones can't be kept in from a web page (iOS suspends it when locked or in the
  background); they rejoin when shown, as before. The same day the user asked for phone
  browsers to keep the screen on while in voice or a call (Screen Wake Lock), always, not as a
  setting: a phone no longer locks by itself mid-call (it still costs battery, and locking it
  yourself still works). Not built: a silent sound to keep the page "playing" (a hack the
  browsers may detect).
- **"@time" timestamps** (built 2026-12-04, see "@time" under Timestamps in `docs/messages.md`):
  the user asked for Discord's "@time" shortcut, keeping in mind that "@" also mentions people.
  "@time" alone lists the formats for now first and the people whose names start with "time"
  under them (so Enter takes a timestamp; someone called "time" is a few rows down, or reached
  with "@timex..."); "@t" to "@tim" add one "@time" row after the people. Discord reads the words
  with the Chrono library; adding a dependency wasn't allowed from the chat, so
  `utils/timePhrase.js` is a small parser of its own: English words and numbers only (Russian,
  Japanese and Thai readers get a hint that says so), looking forward like Discord's.
- **Double-click on a message** (built 2026-12-04, see Double-click on a message in
  `docs/client.md`): the user asked for a setting, saved per device rather than on the account,
  for what double-clicking a message does: nothing by default, reply, or react with an emoji
  they choose. React toggles (as the hover menu's quick reactions do). A double tap on touch
  screens does the same; with it set, double-clicking a message's text no longer selects a word
  (code blocks and links keep theirs).
- **Music on iPhones** (2026-12-10, see iPhones and iPads under Sounds in `docs/client.md`): a
  friend of the user's music stopped as soon as the Home Screen app opened (iOS 27.2.1, not in
  voice). The likely cause, from WebKit's source: our sounds' audio context was left running and
  iOS restarts it on coming back to the app. It's now suspended when idle and not started by a
  tap; the cost is that message dings come from the notification only. Not checked on a real
  iPhone yet. A second friend couldn't reproduce it (iOS version unknown). Separate, and not fixed:
  other apps' music and videos stop while in voice on an iPhone. Safari's microphone capture
  doesn't mix with other apps (WebKit's `AudioSessionIOS.mm` never asks iOS to), and a web page
  can't change that; a native iOS app could. Not used: `navigator.audioSession.type = 'ambient'` (WebKit's source suggests it
  wouldn't help on iOS 27, and it would make videos follow the silent switch).
- **Hidden results in polls** (built 2026-12-11, see Hidden results under Polls in
  `docs/messages.md`): the user asked for votes to be hidden until a poll closes. They chose the
  plain name "Hidden results" (over Sealed poll, Blind poll and Secret ballot), showing only how
  many people have voted meanwhile (no names, and the author sees no more than anyone), and the
  server holding the votes back in guilds (bots included) rather than the app just not showing
  them. In DMs and groups only the app can. Who voted for what shows once it closes, as in any poll.
- **Deleted videos and ghost notifications** (2026-12-16, see Videos in the corner in
  `docs/uploads.md` and Clearing read chats in `docs/realtime.md`): the user reported that a
  playing video kept playing after its message was deleted (it went to the corner like a video
  you left), and that notifications read on one device stayed up on others ("reading it in one
  place should dismiss it everywhere"). A deleted message's video now stops, in its message, the
  corner or its window. For notifications, what the server had sent is now kept in the database
  (it was lost on every restart, leaving notifications up for good), and a page that opens or
  comes to the front closes its browser's notifications for chats read elsewhere. A browser with
  no page open still can't be reached until it next opens one (web push must show something for
  every push). The user then said (2026-12-22) they meant the in-app ones too: the unread dots,
  counts and mention badges on their other devices stayed until a reload, since only bot DMs
  said they'd been read. Reading a DM, group or guild channel now tells all their devices.
- **Muting streams on iPhones** (2026-12-20, see Playback in `docs/voice-and-calls.md`): a friend
  of the user couldn't mute a stream on iOS. Voices and streams there play through Web Audio
  again, as iOS ignores media elements' volume; the cost is that Settings no longer offers a
  choice of speakers on iPhones and iPads (Web Audio can't follow it there). Not checked on a
  real iPhone yet.
- **Post-quantum encryption** (planned 2026-12-23, being built in steps; see `docs/post-quantum.md`): a hybrid of
  P-256 and ML-KEM-768 for DMs, groups and calls. The user chose: a new recovery code for
  everyone who upgrades, a banner that can be dismissed and comes back weekly, an account
  switching only once all its devices from the last 30 days are ready, and `@noble/post-quantum`
  now rather than waiting for browsers. Old messages stay as they are at first and are converted
  later by their authors' apps, so the old formats can be removed once everyone on live has
  switched. Dropped: deriving the new keys from the identity key (a quantum computer could derive
  them too).
- **Back closes menus on phones** (2026-12-23, see the phone panes in `docs/client.md`): the user asked
  that Back close a held message's menu, and other menus like it, instead of leaving the chat. In a
  submenu it goes back to the menu first. Dialogs and the full profile are as before.
- **Videos wrongly said not to play** (2026-12-25, see When a video fails in `docs/uploads.md`):
  the user got "This video can't play in this browser" for videos that had played before, mostly
  in the desktop app, which has no service worker and so plays whole decrypted copies: the
  cache revoked them past 256 MB with their players still on the page, and every other failure
  (a dropped connection too) was blamed on the format. Players now hold their copy, failures are
  tried once more, and "can't play" is only for a video whose data is there. Accepted: an
  open chat's played videos can go over the 256 MB until it's left.
- **Audio files** (2026-12-31, see Audio files in `docs/uploads.md`): the user found sounds sent as
  files had no player. They chose a player for every format browsers play, webhooks' files
  included, with a plain seek bar; converting the others (WMA, AIFF) isn't done. They also asked
  that file boxes always be on a line of their own rather than inline with the text.
- **Phone or computer, and when a chat is read** (2026-12-31, see When a chat is read and Phones
  while you're at a computer in `docs/realtime.md`): after the read syncing above, the user got
  notifications only on their phone when on both, and chats looked read on the desktop without
  being opened. A chat left open on an unfocused computer was being marked read as messages came,
  and that now cleared it everywhere. They chose to do it as Discord does: a chat is read only
  while its window is in front, and phones stay quiet while you're using your computer, for 1 to
  10 minutes after your last input (default 5). In the desktop app that's input anywhere on the
  computer. Beyond Discord, as far as we could find out: what's still unread when you leave is then
  sent to the phone. Calls ring on both.
- **Middle-click scrolling on Linux** (2027-01-01, see Window in `docs/desktop-and-site.md`): the
  user wanted Windows' autoscroll in the desktop app. Chromium has it but leaves it off on Linux,
  so the app switches it on; Windows is unchanged.
- **Screen sharing on Wayland** (2027-01-01, see Screen sharing in `docs/desktop-and-site.md`): our
  picker refreshed its thumbnails every 4 s, and on Wayland each refresh opened the system's own
  picker, so nobody could share. The user chose to leave it to the system there: the browsers'
  Go Live dialog with "Share sound", then one system prompt per share, one screen or window each
  (Hyprland's portal ignores `multiple`). Windows, macOS and X11 (XWayland too) keep our picker.
- **Linux desktops with no notification service** (2027-01-01, see Notifications in
  `docs/desktop-and-site.md`): the app froze (Fedora with Hyprland and no daemon, where KDE's
  service file made the name activatable but never answer). The user chose asking the service with
  a real call and a 1 s limit before each use, falling back to toasts in the app and asking again
  now and then; not checking whether the name is activatable or owned. Accepted: a service that
  hangs right after answering can still block. Dropped for now: sending notifications over D-Bus
  ourselves instead of through Electron, which would close that too.
- **Custom themes** (2027-01-01, see Custom themes in `docs/client.md`): the user asked for themes
  people make themselves, as JSON files. Chosen: kept per device like the theme choice, not
  synced to the account (that would need server storage and a privacy policy change); JSON import and
  export, with no colour-picker editor for now; colours only for now, without borrowing the Halloween
  or Christmas decorations. Advised against: CSS in the file (it could load other sites'
  pictures, or hide or fake parts of the app such as a "key changed" warning).
  A guide for making one is on voicaw.com/themes/, linked from Settings.
- **Known issues:**
  - On Linux with Wayland the desktop app can't tell how long the whole computer has been idle, so
    there only input in Voicaw keeps your phone quiet.
  - Keycap emoji (1️⃣) and Unicode 15.1+ emoji (🙂‍↔️) show in the system font while typing
    (digits are kept out of the Twemoji font; 15.1 isn't in Twemoji 15).
  - The Playwright WebKit build crashes opening the emoji picker (see `e2e/README.md`); real
    iPhones are fine (the web app in Safari, tested by a friend of the user, 2026-10-13).
  - Spellcheck draws its own underlines only in the editors (message box, documents): plain
    text boxes (titles, bio, task fields) keep the browser's, which can disagree with our
    suggestions there. Our dictionaries are English only (UK, US); other languages fall back
    to the browser's (or the desktop app's) own checker.
  - npm 11 warns that the install scripts of `esbuild` and `uiohook-napi` (the desktop app's
    push to talk hook) aren't in an `allowScripts` list yet. They still run today; a future npm
    will need them approved (`npm install-scripts approve`).
