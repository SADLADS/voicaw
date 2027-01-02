# Desktop app, Android app and info site

## Desktop app (Electron)

`electron/` wraps the client for Windows, macOS and Linux, adding only what a browser can't do.
Electron can't start on this server (no display): its main-process
logic has unit tests (`electron/test/`), and `e2e/desktop.mjs` checks the page side in Chrome
with a stand-in for the bridge. Check real behaviour on a desktop.
- **The page ships inside the app** (`protocol.js`): the client build (`npm run
  build:electron`, into `build/`, packaged as the `app` resource) is served at `voicaw://app/`, a
  privileged standard scheme, so it has a real origin (in the API's `allowedOrigins`), web
  security stays on, and routes are real paths (`BrowserRouter`; unknown paths get
  `index.html`, missing files 404, nothing outside the folder). The code holding the keys is
  what was installed, not what a server sends that day. No service worker there. Every page is
  served with a Content-Security-Policy header (`pagePolicy`, since 2026-11-18: the build's
  policy, see Content-Security-Policy in `docs/client.md`, plus `frame-ancestors 'none'`, the
  inline scripts' hashes worked out from the file), so no script but the app's own files runs
  in a page that has all of `preload.js`.
- **Window** (`main.js`): one instance (a second start focuses it), size and place remembered,
  no menu (a minimal one on macOS for copy/paste), dev tools only in a development run
  (Ctrl+Shift+I). Links to other sites open in the browser; the window never leaves
  `voicaw://app`. Only the app's pages get permissions (microphone and camera; notifications;
  screen capture, only of what was picked).
  `backgroundThrottling` is off so ringing and voice work from the tray.
  On Linux, middle-click scrolling (click, then move the mouse) is turned on with Chromium's
  `MiddleClickAutoscroll`, which it leaves off there (2027-01-01). Whether a middle click also
  pastes into a text box is the desktop's setting, not ours.
  The only other windows the page may open are popped out (`windowOpen.js`, by name): a
  screen share (a blank window named `voicaw-stream`; see Screen sharing in
  `docs/voice-and-calls.md`) and Watch Together's player (`voicaw-watch-together`, only on
  `voicaw://app/popout.html`, which YouTube's player needs for its Referer; see Watch Together),
  both drawn into by the page itself: the app's icon, no menu, never navigate (but to
  `popout.html`: Electron reports a window's first load as `will-navigate` too, and blocking it
  left Watch Together's window black), open nothing, and may only go full screen. They stay open while the main window is in the tray. The app's
  own other window is the in-game overlay (below).
- **Title bar** (2026-10-28, Discord's): the main window has no frame of its own
  (`titleBarStyle: 'hidden'`; macOS keeps its own buttons, moved into the bar with
  `trafficLightPosition`), and the page draws one on every page, the login screen too
  (`components/DesktopTitleBar.jsx`, `assets/css/titleBar.css`), in the rail's colour of the
  current theme: back and forward at the left (`history.back()`/`forward()`, as the mouse's side
  buttons; greyed out with nowhere to go, from the Navigation API), the page's title in the
  middle (what the window title says, `usePageTitle`'s `useShownTitle`) with the guild's icon in a
  guild, then the inbox (below) and, but on macOS, minimise, maximise/restore and close at the
  right. Close is the window's own (to the tray if that's on). The bar drags the window
  (`-webkit-app-region`). Bridge: `getWindowState`/`onWindowState` (`{ maximized, fullScreen,
  focused }`; the title dims while the window is in the background) and `windowAction`. It shows
  only when the bridge has `windowAction`: never in a browser or on a phone. The page starts
  below it (`html.has-title-bar` shortens `--vc-app-height` by `--vc-title-bar-height`, 32px), and
  what covers the whole window (dialogs, the image viewer, the file drop) starts below it too, so
  the bar stays usable. Checked by `e2e/titlebar.mjs` (stand-in bridge); maximise and minimise
  need a window manager, so they couldn't be checked under Xvfb.
- **Inbox** (2026-10-28): the title bar's inbox lists what notified you over the last 30 days
  (at most 50), newest first, unread ones dotted; clicking one opens it as its notification
  would. Nothing new is stored for it: `GET /api/inbox` (`server/inbox.js`) works it out from
  the existing tables (as the user asked, server-side but no less private): a DM, group or bot
  DM's newest message from someone else (one per conversation, as their pushes replace each
  other), unless the conversation is muted now; in guilds every message mentioning you
  (`guild_mentions`) or replying to you, in channels you can still see, unless your level there
  is None; never from someone (or a webhook) you blocked; deleted messages go with their rows.
  Each entry carries the payload its push carried (`buildDmPushPayload`, `buildGroupPushPayload`,
  `channelPushPayload`), so the app words it with `notificationFromPush` (`hooks/useInbox.js`),
  decrypting DM and group previews on the device: the server sends only the ciphertext it
  already holds. Since it's worked out now, it follows today's mutes and levels, not those of the
  time; reactions, calls and pins aren't in it (yet).
- **YouTube players** (`youtube.js`): YouTube refuses to play an embed without a Referer
  ("Error 153: Video player configuration error"), and Chromium sends none from `voicaw://`
  pages, so requests for youtube(-nocookie).com `/embed/` pages get `https://app.voicaw.com/`,
  what the web app sends anyway (see YouTube links in `docs/messages.md`).
- **Right-click and spellcheck** (`spellcheck.js`): the page draws its own right-click menus and
  checks spelling itself, as in a browser (see Spellcheck and Right-click menus in
  `docs/client.md`), so Electron shows no menu. Its own checker (set to the system's languages
  that have a dictionary, else `en-GB`; Electron downloads dictionaries on first use, macOS uses
  the system's) still underlines plain text boxes, and everything when the page has no
  dictionary for the language; the page then asks it for suggestions (`spelling.isMisspelled` /
  `suggestions`, webFrame in the preload) and keeps its custom dictionary to the account's words
  (`setSpellingWords` → `syncSpellingWords`). The menu's Paste is Electron's own (`paste`).
- **Bridge** (`preload.js` → `window.voicawDesktop`, wrapped by `client/src/utils/desktop.js`
  `desktop`, null in a browser): `notify`, `onInAppNotification` / `onInAppNotificationClose`
  (notifications Linux couldn't show, below), `getIdle` (how long the computer has had no input, or
  that it's locked: `idle.js`; see Phones while you're at a computer in `docs/realtime.md`), `setUnread`, `getSettings` / `updateSettings`,
  `checkForUpdates` / `installUpdate`, `getScreenSources` / `chooseScreenSource`, `paste`,
  `spelling` / `setSpellingWords`, `fetchPage` (a linked page for an encrypted chat's link
  preview, `pageFetch.js`; see Link previews in `docs/messages.md`), `saveFile` (start / append /
  finish / cancel: a big attachment written to where the Save dialog says as it's decrypted,
  `fileSave.js`; see Big files in `docs/uploads.md`), `downloads` / `onDownload` (the download
  popup, below), `getActivities` / `onActivities` (Rich
  Presence, below), `setOverlayVoice` (the in-game overlay, below), `onNavigate`, `onShortcut`,
  `onUpdateReady`. The main process only answers the app's own frames (`fromApp`: the main
  page's, never the overlay's, which shares its origin) and checks what it's given
  (`cleanNotification`, `cleanChanges`, `cleanVoiceState`).
- **The saved login** (`loginStore.js`, bridge `login.get` / `login.set`, synchronous IPC; built
  2026-11-19): the login token in `login.json` in the app's data folder, written by Node (a
  temporary file moved over it), and preferred to localStorage once it holds one. A Windows PC's
  Chromium storage kept going back to an expired month-old token after every login; see The
  saved login in `docs/auth-and-encryption.md`. Since 2026-11-20 the page never sees the token:
  the main process takes it from the API's login cookie and adds it to the page's requests
  (`apiLogin.js`, for the API address in the build's `voicaw-api.json`), and `login.get` gives
  only who is logged in (The login cookie in `docs/auth-and-encryption.md`).
- **Download popup** (`downloads.js`, client `DownloadsPopup.jsx` and `hooks/useDesktopDownloads.js`;
  2026-10-29, as a browser's download bubble): every file the app saves shows "Download
  complete" under the title bar's right-hand corner, with the file's name and folder and Open
  file, Show in folder and Delete (to the bin, else for good). Both ways of saving end there:
  `<a download>` (files the page has whole: Electron's own download after its Save dialog, the
  session's `will-download`) and big attachments written piece by piece (`fileSave.js` finish).
  The page only hears an id, the name and the folder's name; the main process keeps the paths
  (the last 50), so the page can't open or delete anything else. Open never runs a program
  (`.exe`, `.msi`, `.sh`, `.AppImage`, `.desktop`... `PROGRAM` in downloads.js; since
  2026-11-18): it shows it in its folder instead, so a script in the page couldn't save and
  start one after a single Save dialog. On Windows, files written piece by piece get the
  "came from the internet" mark (a `:Zone.Identifier` stream, ZoneId=3; since 2026-11-20) as
  Electron's own downloads do, so Windows warns before running one. It goes 8 s after the last
  file, not while the pointer or focus is on it; Open closes that file's entry. Browsers show
  their own, and the Android app a notification (below).
- **Notifications** (`notifications.js`): the server sends what would be a web push over the
  websocket (see Push notifications); `hooks/useDesktopApp.js` (in `Layout`) turns it into
  text with the service worker's `notificationFromPush` (DM previews decrypted on the device,
  same previews setting) and a data-URL picture, and the app shows it, one per tag (taken down
  by `closeNotification(tag)` when the chat is read anywhere; see Clearing read chats in
  `docs/realtime.md`). A click
  shows the window and navigates to its `url`. They're `silent`: the page plays the app's own
  sounds (see Sounds). On/off is Settings → Notifications
  (`pushService` treats the app as always permitted).
  On Linux, Electron's `show()` and `close()` are synchronous D-Bus calls in the main process
  (libnotify), and with no working notification service they freeze the whole app until they time
  out (125 s and 25 s measured; `Notification.isSupported()` doesn't block, but says yes anyway).
  So there (since 2027-01-01) every show and close first has `notificationService.js` ask the
  service something (`GetServerInformation`, through `busctl`, `dbus-send` or `gdbus`, killed after
  1 s): neither an activatable name nor a missing owner says whether it would answer. No answer:
  the main process hands the notification back (`onInAppNotification`) and the page shows it as a
  toast (`showNotificationToast`, see Toasts in `docs/client.md`), and the service is asked again
  at most every 30 s, when something arrives. Never call Electron's `Notification` anywhere else.
  Left: a service that hangs between answering and the call itself can still block it.
  `e2e/notificationservice.mjs` runs the real app on a D-Bus whose service only sleeps.
- **Screen sharing** (`screenShare.js`): Electron has no picker of its own for
  `getDisplayMedia`, so the share button opens ours (`voice/ScreenPicker.jsx`: Screens and
  Windows tabs with thumbnails from `desktopCapturer`, refreshed every 4 s, the app's own
  window left out; double click or Go Live). The page then says which (`chooseScreenSource`)
  and calls `getDisplayMedia` as a browser would; the session's display media handler answers
  with that source, once, within a minute, only for a source just listed and only for the
  app's own page; anything else is refused (the page gets an AbortError, shown as nothing).
  **Sound** ("Share sound", on by default) on Windows and on Linux with PipeWire (not macOS).
  **Windows** (`processSound.js`, built 2026-12-16): Electron's `loopback` asked with
  `restrictOwnAudio` (Electron 44 turns that into Chromium's "loopback without Chrome") still
  carried the call's voices to viewers on Windows 11, so the app records the sound itself, as
  Discord and OBS do, with Windows' per-process loopback (WASAPI `PROCESS_LOOPBACK`, Windows 10
  2004 / build 19041 and later): game capture's helper, `voicaw-capture.exe --sound`
  (`game-capture/helper/stream-sound.cpp`), records **a window's program only** (the
  window's process and the ones it started; `--sound window --hwnd`) or, for **a whole screen,
  everything but the app** (`--sound screen --pid`, excluding the main process's tree, which
  holds the audio service playing all our sound). It writes 48 kHz stereo 16-bit PCM on stdout
  (silence when nothing plays for 60 ms, so the sound keeps time) and says `started` / `error`
  on stderr; main sends the PCM to the page (`desktop:process-sound` events, whole frames),
  which feeds it to a `MediaStreamTrackGenerator` (client `voice/processStreamSound.js`) and
  publishes it as the share's sound; getDisplayMedia then gets no sound. `screenShare.js`'s
  `choose()` keeps what was picked (`soundTarget()`); the recording stops with the share, a
  reload or quitting. Before build 19041, or a development run without the helper
  (`soundFrom: 'system'`), Chromium's loopback is still used. A window whose sound comes from
  another process (a UWP app's frame host, a program playing through a separate audio
  server) shares no sound. Not yet run on Windows by us: checked by unit tests and a MinGW build.
  **Linux** (`streamSound.js`, built 2026-11-02; the user chose the whole system's sound minus
  Voicaw's, as on Windows, over picking one program): Electron's `loopback` is Windows only, so
  while a share with sound is on, the app makes a virtual microphone, "Voicaw stream sound"
  (`pw-cli create-node`: a null-audio-sink with `media.class=Audio/Source/Virtual`, priority 0 so
  it's never anyone's default, named `voicaw-stream-sound-<pid>`), and links every program's
  playback (`Stream/Output/Audio` nodes from `pw-dump`) into it with `pw-link`, besides the
  speakers it already plays to. Never the app's own: nodes whose `application.process.id` is
  one of the app's processes (`app.getAppMetrics()`: the audio service plays our sound).
  Mono and centre channels go to both sides, left and right ones to their side, LFE nowhere;
  a program's own volume carries over, the speakers' doesn't. Programs that start playing
  during the share are linked within `POLL_MS` (2 s, a `pw-dump` each time; it can print
  more than one JSON list, `parseDump` reads them all). The page records the microphone
  (found by its name: `getUserMedia` with echo cancellation, noise suppression and gain off)
  and publishes it (see Screen sharing in `voice-and-calls.md`); it's left out of Settings →
  Voice & Video's microphones. The node goes when the share stops (the page's
  `stopStreamSound`), when the page reloads or crashes, and when the app quits (synchronously,
  in `will-quit`); one left by a crash is removed by the next share. Only PipeWire's own tools
  (in every PipeWire install), no native module; without them (plain PulseAudio, which can't
  play one program into two places) "Share sound" isn't offered. A Voicaw web app open on the
  same computer and in the same call is another program, so its sound is shared too.
  macOS needs Screen Recording permission (the picker says where).
  **Wayland** (`systemPicker.js`, 2027-01-01): the system asks what to share
  (xdg-desktop-portal), and every `desktopCapturer.getSources()` opens its picker and returns
  only what was picked. So there (`desktop.systemPicker`) our picker is never shown: the share
  button opens the browsers' small dialog (`voice/GoLiveDialog.jsx`) with "Share sound"
  (`getScreenSound()`, which lists nothing), and the display media handler calls `getSources()`
  itself, once per share: screens and windows in one call (apart, each opens a picker), no
  thumbnail, refused unless exactly one source comes back. Cancelling refuses the request
  (nothing shown, no second try), as does another request while the picker is open.
  `systemPicker` needs the app itself on Wayland (Chromium's `ozone-platform`, known before
  `main.js` runs) and the variables Chromium's capturer checks before using the portal. With
  `--ozone-platform=x11` in a Wayland session it's off, though Chromium's capturer still uses the
  portal there, so our picker would still reopen the system's (known, not handled).
  The capture is a second portal session; Chromium passes it the first one's restore token, so a
  portal that gives one doesn't ask twice. Hyprland's gives one only if its picker's "allow a
  restore token" box is ticked: `allow_token_by_default = true` under `screencopy` in
  `~/.config/hypr/xdph.conf` ticks it (from the sources; not yet tried on a real Hyprland).
  `e2e/waylandshare.mjs` checks the page's side with a stand-in bridge.
- **Game capture** (Windows; `gameCapture.js`, `game-capture/`, client `voice/gameCapture.js`;
  built 2026-11-10, as Discord's and OBS's game capture; the user chose OBS's hook): a game in
  exclusive full screen never reaches the desktop, and Chromium's capturers (Windows Graphics
  Capture, DXGI duplication, GDI; picked by Windows version, `desktop_capture_device.cc`, no
  switch changes it) then show viewers one frozen frame until the game loses focus (reported with
  Dota 2). So the picker has a **Games** tab (first, while a game runs: Rich Presence's
  processes and the running Steam games, `gamePidsForCapture` in `main.js`; their windows from
  `voicaw-capture.exe --list`, kept only when they're also among desktopCapturer's windows).
  Going live on a game shares its window as before (`chooseScreenSource` with that window's
  source: the sound, Windows' system sound, comes with it, and it's the fallback), then
  `voiceClient` `shareGame` starts game capture and, once frames come, swaps them into the same
  screen share (LiveKit `replaceTrack`, ours so LiveKit never stops or re-captures it; viewers
  notice nothing but the picture moving) and stops the window's capture. The frames are scaled
  down to the chosen resolution (LiveKit lays a screen share's layers out at the track's own size;
  `scaledEncodings`, again when the game resizes) and come at the chosen frame rate.
  **How**: OBS 33.0.1's graphics hook (`graphics-hook64/32.dll`), its inject helper and its
  offsets program, unmodified and code-signed as OBS ships them, fetched by `game-capture/prepare.mjs` from OBS's
  official Windows zip (pinned SHA-256) into `game-capture/dist/`, shipped as the app's
  `resources/game-capture/` (`builder.config.js`, which refuses a Windows build without them).
  Our helper `voicaw-capture.exe` (`game-capture/helper/`, C++, MSVC in the release workflow,
  MinGW in Docker on Linux: `build-helper.sh`) speaks the hook's protocol (`hook-protocol.h`, our
  own declaration of OBS's `graphics-hook-info.h` layout, size-checked): runs the offsets
  program, holds the keepalive mutex, injects the hook the anti-cheat-friendly way (a Windows
  message hook on the window's thread, OBS's default), fills in the hook's info, signals it to
  start, then copies the hook's shared texture (a legacy D3D11 handle, opened on whichever GPU it
  belongs to) into a ring of four textures shared as NT handles, duplicated into the app's main
  process, and says which slot holds each new frame (JSON lines on stdout; commands on stdin:
  free, retire, fps, stop). The hook's own log comes through its pipe as log lines. Main imports
  each frame (`sharedTexture.importSharedTexture`, GPU to GPU: Electron duplicates the handle,
  so our ring is reused) and sends it to the page (`sendSharedTexture`); the sandboxed preload's
  receiver hands it to the page, which writes `getVideoFrame()` into a `MediaStreamTrackGenerator`
  (dropping frames rather than queueing past two); a slot is freed when every reference is gone
  (`allReferencesReleased`). After a resize the helper makes a new set (`gen`), and the app
  retires the old one. Only a window just listed can be captured, and only by the app's own page.
  **When it can't** (the share stays the window's, with the reason, `voice.errors.gameCapture*`):
  a game run as administrator (Windows keeps a normal program's hook out), an anti-cheat that
  blocks the hook, a game the hook gets no frames from within 20 s (Vulkan: OBS's Vulkan layer
  isn't registered; it would load into every Vulkan program on the computer, so it's left for
  the user to decide), 10-bit or 16-bit-integer pictures (only BGRA, RGBA and FP16 are copied;
  HDR games would need a conversion shader), and a game drawn on another graphics card than
  Electron's (laptops with two: the import fails, OBS has the same limit). A game closing ends
  the share. Licence: OBS's files are GPL v2; `LICENSE-OBS.txt` and `SOURCE-OBS.txt` ship beside
  them, the release workflow attaches OBS's source archive to every release, and Settings →
  About → Credits says so in the Windows app. They're packed byte for byte (checked 2026-11-10,
  OBS's signatures intact): if Windows code signing is ever set up, keep electron-builder from
  re-signing them (they'd no longer be OBS's files, which anti-cheats recognise). Nothing new is stored or sent: the frames go out as
  the screen share did. **Untested on Windows** when written (no Windows host here): the helper
  was compiled and its argument and error paths run under Wine, the main process's side is unit
  tested against a stand-in helper, and the page's side end to end in Chrome with stand-in frames
  (`e2e/gamecapture.mjs`); the hook, the helper's capture and Electron's import need a real
  Windows PC with a game (README "Desktop app" has the steps).
- **Tray and badge** (`tray.js`): Open / Quit menu, and what's unread the way Discord counts
  it (`unreadSummary`: unread DMs and group messages plus guild mentions; guild messages that
  don't mention you don't count): a red dot on the tray icon, the count as the macOS dock
  badge, a red dot overlay on the Windows taskbar, or on Linux the launcher count (Unity, KDE)
  and a red dot on the window's own icon (what most taskbars show). The browser tab's
  favicon gets the same dot (see Favicon dot in `docs/client.md`).
- **Settings → Desktop App** (`DesktopAppSettings.jsx`, only in the app; stored by
  `desktopSettings.js` as `desktop-settings.json` in the app's data folder): keep running in
  the tray when closed (default on; macOS always), start at login (default on, as Discord's, since 2026-10-12; installs from before that got it
  turned on once, `startAtLoginChosen` marking a choice made in the box; `autoStart.js`: login
  items, or `~/.config/autostart/voicaw.desktop` on Linux; starts in the tray with `--hidden`), and
  global shortcuts for toggle mute / toggle deafen and the overlay's (`shortcuts.js`,
  `globalShortcut`; recorded from a key press with a modifier, `acceleratorFromEvent`; a key
  another app holds is reported; on Wayland they go through xdg-desktop-portal, see below), Activity's "Share what I'm playing" (Rich Presence, default
  on), and In-game overlay's "Show the overlay in games" (default on) and its corner.
- **Global shortcuts on Wayland** (`shortcuts.js`, 2027-01-02): Electron hands them to
  xdg-desktop-portal, after setting up a session. Releasing the last key while that's under way
  closes the session and Electron never asks for later keys, though `register()` still returns
  true (found with Electron 44.9.3). The overlay's key being taken and given back at every start
  did that, so mute and deafen usually never registered. So on Wayland keys aren't checked
  that way (the portal never says a key is in use anyway), and a change adds the new keys
  before releasing the old. Hyprland only lists the shortcuts (`hyprctl globalshortcuts`):
  the person binds the keys in its config, which Settings says there (`shortcutsNeedBinding`).
- **Push to talk in other apps** (`pushToTalk.js`, built 2026-10-27; see Push to talk in
  `docs/voice-and-calls.md`): `globalShortcut` only reports presses, so holding a key goes
  through a keyboard hook, `uiohook-napi` (libuiohook: a low-level hook on Windows, XRecord on
  X11, an event tap on macOS; N-API prebuilds for Windows, Linux and macOS, so nothing is
  compiled; loaded on first use). The page asks for it (`setPushToTalk(key)`, from
  `useDesktopApp`) only while it's in voice with push to talk on and a key chosen, and gets
  only that key's down and up (`onPushToTalk`); a reload or a crashed page stops it.
  Where the system refuses (macOS without Accessibility, no X display) `setPushToTalk`
  resolves false and Settings → Voice & video says so; the key then works only while Voicaw
  has focus, as in a browser. On Linux, Wayland apps' keys aren't seen (only X11 and
  XWayland ones). The keys (`PUSH_TO_TALK_KEYS`) match the client's list (a client test
  checks); `test/pushToTalk.test.js` uses a stand-in hook (loading the real one with no
  display makes the process fail as it exits). Checked under Xvfb with presses from another
  X client (V, left Ctrl, the back button).
- **Rich Presence** (`richPresence.js`, `gameLookup.js`, `gameActivities.js`; built 2026-10-09):
  games that show what you're doing in Discord tell the app instead, unchanged, and everyone
  sees it (see Activities in `docs/realtime.md`). Games talk to a local socket,
  `$XDG_RUNTIME_DIR` (else `TMPDIR`...) `/discord-ipc-N` or the pipe `\\?\pipe\discord-ipc-N`,
  in Discord's RPC protocol (frames of opcode, length, JSON: HANDSHAKE with the game's Discord
  application id, then SET_ACTIVITY; answered with READY and a stand-in user, PING/PONG,
  SUBSCRIBE said yes to, anything else an error), using the first one that answers. The app
  takes the first free slot of 0-9 (removing a dead socket file left behind), so a Discord
  started first keeps slot 0 and the games; started after Voicaw, it gets slot 1 and Voicaw
  gets them (as arRPC). An activity lasts until it's set to null or the game disconnects.
  At most 20 connections: one that hasn't sent its HANDSHAKE within 10 s is closed, and when
  full, the oldest connection showing nothing makes room (one showing an activity never does), so
  a program holding idle connections can't keep games out (2026-11-20, security audit).
  **Nothing is asked of Discord** (decided 2026-10-09): the application id means nothing
  without Discord's catalogue, so the game's name and picture are found from the process id the
  game sends (`gameLookup.js`): first Steam, from `SteamAppId`/`SteamGameId`/`STEAM_COMPAT_APP_ID`
  in the process's environment (Linux, `/proc`; Proton games too) or the program's or an
  argument's path under a library's `steamapps/common/<dir>` (Wine's `Z:\` paths too) matched
  to that library's `appmanifest_<id>.acf` (libraries from `libraryfolders.vdf`; Steam's own
  tools such as Proton skipped), giving the name and the cover from Steam's
  `appcache/librarycache` (`<id>_library_600x900.jpg`, newer Steam's `<id>/` folder; else the
  header, else the icon). Games behind anti-cheat (Easy Anti-Cheat, BattlEye: Rust...) refuse to
  let other programs open their process, so on Windows `Get-Process` gives no path (2026-10-12:
  Rust showed as "a game"): then WMI's `ExecutablePath` is tried, and failing that the process
  name alone ("RustClient") is matched to the Steam game whose install folder holds that
  program (`steamGameForProgram`, its top or one folder down). Otherwise the program: Windows' product name or description (one
  PowerShell call; engine names like "Unity Player" skipped), a macOS `.app`'s name, a Wine
  program's `.exe`, a runner's script (python, java...), else the file name (all lower case capitalised:
  `feishin` → Feishin); its icon on
  Windows and macOS (`app.getFileIcon`; Linux only has the theme's generic ones). Nothing found:
  no name (people see "a game") and a gamepad. Pictures are cropped square and made at most
  128 px (`pictureFrom`: covers JPEG, icons PNG), looked up once per game. A game whose big
  picture (`assets.large_image`) is a web address (`https://…`, or Discord's
  `mp:external/<hash>/https/host/path`, turned back into the address) gets that picture instead:
  music players do this with album covers on the person's own server (Feishin's "Serve Discord
  images from server" with Navidrome or Jellyfin, added 2026-10-09). The main process downloads
  it (`fetchPicture` / `downloadPicture`: Node's fetch, 8 s, read a piece at a time and dropped
  past 10 MB, redirects only within the same host, an `image/*` that nativeImage can read, so
  PNG or JPEG; private addresses allowed, since it's the person's own computer asking, so a
  home server works, unlike in Discord), caches the last 50 addresses, and shares only the small
  copy: viewers and the server never see the address (it can hold a token) or ask that server.
  Anything else in that field is a Discord asset key, which only Discord can look up, so the
  program's picture is used. The page gets the
  cleaned activities (`gameActivities.js`: Discord's types Playing, Listening, Watching,
  Competing; details, state, start/end in ms, party size, the big picture's hover text) and
  shares them (`setOwnActivities` in `ws-client.js`). A small picture (`assets.small_image`/
  `small_text`) that says playing or paused (`playing`/`play`, `paused`/`pause`: Feishin's keys)
  becomes `smallIcon` 'playing' | 'paused' (2026-10-09), drawn by the page as its own play or
  pause badge on the picture's corner with `smallText` as the hover text. Games' asset-key
  pictures (only Discord can resolve them), other small pictures and buttons aren't shown.
  Discord's `status_display_type` (1 the state, 2 the details; 2026-10-29: Feishin's "Discord
  presence display type" set to the artists still read "Listening to Feishin") becomes
  `statusShows`: the short line under names (`ActivityLine`, `activityStatusText`) then shows
  just that text (the artists, no "Listening to"; asked for the same day), falling back to
  "Listening to <name>" when it's empty; the card
  keeps the program's name as its title, as Discord's does.
  **Steam games without Rich Presence** (2026-10-27: FTL showed nothing, as most games don't
  use it): the running Steam games (`runningGames.js` `runningSteamGames`, as the overlay finds
  them, below) are looked for every 15 s while it's on, and each is shared as a plain "Playing
  X" with its Steam cover, timed from when it was first seen (`gameActivities.js`
  `setSteamGames`), unless the same game already has a Rich Presence activity (same Steam app
  id, or same name). Other games without Rich Presence (not from Steam) still aren't detected.
  **Which comes first** (the one shown under names; the card shows up to three): games (Playing,
  Competing) before music and videos (Listening, Watching), then the one started last; a
  game's or player's later updates (the next song) don't move it, so music started after a game
  doesn't take its place, and of two games the newer one shows.
  Turning it off closes the socket and stops sharing Steam games. Checked for real in `e2e/richpresence.mjs`.
- **In-game overlay** (`overlay.js`, `overlayPreload.js`, `runningGames.js`, `gameWindow.js`; client
  `overlay.html`, `src/overlay/`, `hooks/useGameOverlay.js`, `utils/overlay.js`; built
  2026-10-19, as Discord's): while you're in a voice channel or call **and** a game is running,
  a small window over the game lists who's there (you first, then in the order they joined;
  the green ring while they talk, mute and deafen icons; the others dimmed while locked) and
  shows the app's notifications as toasts (6 s, three at most) instead of the system's.
  - **A game** is a Rich Presence activity that's Playing or Competing (not music or videos),
    or a Steam game among the running programs (`runningGames.js`, so games without Rich
    Presence count): on Linux any of our processes with Steam's `SteamAppId`/`SteamGameId` in
    its environment (Proton games too) or a `steamapps/common` path among its arguments; on
    Windows WMI's paths under `steamapps\common` (one PowerShell call); on macOS `ps`. Steam's
    tools (Proton, the runtime) and app id 0 don't count; the installed apps are listed again
    every 10 minutes. Looked for every 15 s, and at once on joining voice or turning it on, while it
    could show (in voice, overlay on) or Rich Presence is on (which shares them, above); for
    the overlay alone nothing about it leaves the computer. With
    "Share what I'm playing" off, Steam games are still found, but other games aren't (they
    can only say so through Rich Presence's socket, which is then closed).
  - **The window**: transparent, frameless, `focusable: false`, out of the taskbar, always on
    top at the `screen-saver` level (macOS: on every Space, over full-screen apps), the mouse
    going through it (`setIgnoreMouseEvents`). It goes on **the game's screen** (2026-11-03: on
    the pointer's alone it sometimes landed on the other monitor, wherever the mouse was when
    you joined voice), 16 px from the chosen corner (Settings or the overlay itself; default top left),
    exactly the size of its content (the page reports it, `size`; 360×720 at most), so a
    Linux desktop without a compositor (no transparency) only gets a small dark box. Made when
    it's needed and destroyed when it isn't (a renderer costs memory). Never in Gaming Mode
    (gamescope shows one app at a time). It draws over windowed and borderless games; a
    Windows game in exclusive full screen keeps it out (Discord gets in by injecting into the
    game's drawing, which we don't), and so may a Wayland session's own windows.
  - **The game's screen** (`gameWindow.js`): Electron can't see other programs' windows, so the
    system is asked for the biggest visible window of the game's processes (Rich Presence's
    pid; the Steam games' processes, `runningGames.js` keeping their ids): Windows through one
    PowerShell call compiling a little Win32 code (`EnumWindows`, `GetWindowRect`, per-monitor
    DPI aware; never opens the process, so anti-cheat doesn't stop it), Linux through X11's
    `xprop` (`_NET_CLIENT_LIST`, else the root's children, and `_NET_WM_PID`) and `xwininfo`
    (x11-utils), macOS through CoreGraphics' window list in `osascript` (pids and bounds need no
    permission; untested on a Mac). Windows and X11 answer in physical pixels, turned into
    Electron's with `screen.screenToDipPoint`. It appears on the pointer's screen and moves a
    moment later; asked again on unlocking (the game may have moved), when the game's
    processes change, and every 10 s until found (a game can run a while before its window
    opens), never on voice changes (who's talking changes all the time, and a lookup can cost a
    PowerShell). Not found (Wayland games without an X window, no x11-utils): it stays on the
    pointer's screen. Xvfb can't show Electron two screens (RandR monitors are refused, Xinerama
    is seen as one), so the move itself is only covered by `test/overlay.test.js`; the lookup
    was checked against real X windows.
  - **Unlocking**: the overlay's shortcut (Settings → Desktop App → Keyboard shortcuts, "Use
    the overlay", default **Ctrl+Shift+O**, ⌘⇧O on macOS; Discord's is Shift+\`) is only taken
    while the overlay is up, so other apps have it the rest of the time (otherwise it's only
    checked, `applyShortcuts`' `checkOnly`, so a key another app holds is still reported). It
    unlocks it: the window covers the screen, takes the mouse and focus and dims the game; the
    panel adds the channel's name, mute, deafen and disconnect (sent to the main page as
    shortcuts, `onShortcut`: 'toggleMute' / 'toggleDeafen' / 'disconnect'), the corner, Open
    Voicaw (the main window) and Close. The shortcut again, Escape, Close or a click on the
    dimmed part locks it; clicking a toast opens its chat in the main window. "Press Ctrl +
    Shift + O to use the overlay" shows for 6 s when it appears.
  - **What it knows**: only what the main page sends it, through the main process: the voice
    state (`useGameOverlay` in `Layout`, made by `overlayVoiceState`: the voice bar's title,
    each person's display name, picture address (`avatarUrl`), talking, muted, deafened (from
    the guild channel's voice states; calls have none)) whenever it changes, and the
    notifications as the app would show them (previews decrypted by the main page, or "New
    message"). It has no login, keys or API access; its bridge (`window.voicawOverlay`) only
    receives `overlay:state` / `overlay:toast` and sends `overlay:message`, which the main
    process checks (`handle`: only those message types, a corner from the list, a chat path).
    The voice snapshot's `participants` (`voiceClient.js`) is who's in the room.
  - Checked for real in `e2e/overlay.mjs` (the app under Xvfb, a stand-in Steam game, the
    shortcut pressed through XTest).
- **Splash window** (`splash.js`, `assets/splash.html`, `splashPreload.js`; built 2026-10-08, as
  Discord's): a small frameless window (square on Linux, which has no transparent windows without
  a compositor) with the bird in a ring, shown while the app starts. It looks for an update
  (`updater.js` `launch`, up to 5 s; offline or slow, the app just opens) and, if there is one,
  downloads it with the ring filling and restarts onto it before the app opens (decided the same
  day: everyone starts on the latest version, page included). After 10 s of downloading it
  offers "Start anyway" (the download carries on and the page offers it once ready; the main
  window re-announces a ready update when its page loads). Then "Starting" until the main
  window is on screen. Since 2026-11-24 the main window loads hidden behind the splash while it
  looks (`main.js` `startWithSplash`), so the app is on screen as soon as the check is done,
  not a page load later (~300 ms sooner on the dev host); meanwhile asking for the app (the
  tray, starting it again) brings the splash forward, closing the splash quits, an update just
  quits the hidden window with the app, and a window last maximised is maximised only when
  first shown (`maximize()` would show it at once; started at login too). The hidden page is
  already connected and may notify, as the tray's is. Started at login (`--hidden`), there's no splash: the app opens to the
  tray and updates in the background as below. `e2e/desktopsplash.mjs` draws each state and
  starts the real app under Xvfb.
- **Steam Deck Gaming Mode** (`gamingMode.js`, `appImageInstall.js`; 2026-10-13): Gaming Mode
  runs the AppImage, added to Steam as a non-Steam game, as one full-screen "game" under
  gamescope: no taskbar, no tray, no window manager, and Steam counts the game as over once the
  process it started exits. A friend's report (it crashed there, and couldn't be quit, while
  Desktop Mode was fine) wasn't reproducible here; what's below fixes the causes found by reading
  the code. Detected by `XDG_CURRENT_DESKTOP=gamescope` or `GAMESCOPE_WAYLAND_DISPLAY` (Linux only;
  Desktop Mode is plain KDE and is unchanged). There: closing the window quits (closing to a tray
  that isn't there left it running invisibly, Steam still thinking the game ran, and the
  single-instance lock made every new start quit at once); no splash, so no update-and-restart at
  launch (the restarted copy is outside Steam's view); updates download in the background
  without the page being told (no "Restarting…" banner), installing when the app quits, and
  Settings' "Update now" quits without restarting; `--ozone-platform=x11` (gamescope shows X11
  apps through its Xwayland). Settings → Desktop App's tray box still shows but does nothing
  there. **AppImage updates keep the file's name** (everywhere, not only on the Deck):
  electron-updater moved the download in under the new version's name (`Voicaw-1.0.1.AppImage`)
  and deleted the old file, so a Steam shortcut or menu entry pointing at it launched nothing
  after the first update; `keepAppImageName` replaces its install with the same steps writing
  over `$APPIMAGE`. The update that brings this still renames once (the old version installs
  it), so a shortcut made before then needs pointing at the new file once.
  `e2e/desktopgamingmode.mjs` fakes Gaming Mode under Xvfb; not yet tried on a real Deck.
- **Windows installer** (`installer/installer.nsh`, electron-builder's `nsis.include`): the
  one-click installer shows a borderless window like the splash instead of electron-builder's grey
  box: `installer/splash.bmp` / `splash@2x.bmp` (drawn from the splash page by
  `installer/render-art.mjs`: rerun it after changing the splash's look), "Installing Voicaw" or
  "Installing update" (an update runs the same installer) and a flat purple progress bar. It's
  DPI aware, taking the 2x art from 150%. It hooks electron-builder's template: the install
  page's show function restyles NSIS's window, and `customCheckAppRunning` (run just after the
  template's `SpiderBanner::Show`, which shrinks the window into its own box) puts it back, then
  runs the template's own running-app check. Check it after upgrading electron-builder: README
  "Desktop app" (trying the installer under wine).
- **Electron fuses** (`builder.config.js` `electronFuses`, 2026-11-20, security audit): the
  packaged app ignores `ELECTRON_RUN_AS_NODE`, `NODE_OPTIONS` and `--inspect`, and loads its
  code only from `app.asar`, so another program on the computer can't run its own code as
  Voicaw (on macOS that would come with Voicaw's microphone and screen permissions). The
  `file://` fuse stays as Electron has it: the splash window is a local file. Nothing in the app
  forks a Node process. Only the packaged app has them (a development run doesn't).
- **Updates** (`updater.js`, electron-updater): the installed app looks for a new version at
  start (the splash, above) and every 4 hours on the generic feed in `builder.config.js` (`https://updates.voicaw.com/desktop/`: its own static
  site, `/opt/voicaw-updates`, nginx config in `updates/nginx/`, a download page from
  `updates/site/`, filled by `node updates/publish.mjs`; README "Desktop app"), downloads it, and the page offers "Update now" (UpdateBanner,
  Settings → App version, which also shows the app's version); that restarts onto it. It keeps
  looking once one is ready, and "Update now" looks once more first (up to 5 s), so the app
  restarts onto the latest release, not the first one it noticed; electron-updater keeps only one
  download, so a newer one replaces the ready one and "Update now" waits for it, showing its
  progress (`onUpdateProgress`), and offers it again if it fails. A
  development run or an unsigned macOS app can't update itself ('unsupported'). An AppImage
  keeps its file name across updates, and in the Steam Deck's Gaming Mode nothing restarts (both
  above).
- **Signed updates** (`updateSignature.js`, built 2026-11-20 after the security audit): every
  installer on the feed has an `<installer>.sig` beside it, an Ed25519 signature of
  `voicaw/desktop-update/v1`, the installer's name, its version and the SHA-512 of its bytes
  (the file is `v1.` and the signature in base64). The release key never sits on the update
  host: it's made once (`node updates/make-update-key.mjs`, `~/.voicaw-desktop-update-key/`,
  backed up offline like the Android key) on the machine that checks the attestations, which
  signs each release there once they pass (`updates/check-release.mjs` ends with it;
  `updates/sign-desktop.mjs` alone signs a folder; both check the result against the app's key); `publish.mjs` refuses a folder with an installer unsigned or signed by
  another key. The app hashes each download itself (not trusting the feed's hash), finds the
  feed entry with that hash, fetches its `.sig` (Electron's `net`, like the download) and
  checks it with the public key built into `updateSignature.js` (`UPDATE_PUBLIC_KEY`; a build
  for another update site brings its own with `VOICAW_UPDATE_KEY`, carried in the packaged
  `package.json` with the feed's address). Until it passes, nothing is offered or installed;
  electron-updater's `install()` (which "Update now", the launch and the install on quit all
  call) is wrapped to let only the checked file through, unchanged since (path, size, time).
  A failed check is a failed update (Settings → App version's error); the next look tries
  again. So whoever can write to updates.voicaw.com can't ship code to installed apps any more,
  only hold updates back. Apps from before this release still install whatever the feed
  names; losing the key means every app has to be reinstalled by hand to update again.
  Windows installers aren't code-signed (SmartScreen still warns on a first install).
- **Releases built by GitHub** (`.github/workflows/desktop-release.yml`; README "Desktop app"): a pushed `desktop-vX.Y.Z` tag builds the Linux and Windows installers
  on GitHub's machines from that commit (the version stamped in by `VOICAW_VERSION` in
  `builder.config.js`, `electron/package.json` untouched), attests each file and feed
  (`actions/attest-build-provenance`: Sigstore, in its public log) and makes a GitHub Release.
  Its actions are pinned to commit SHAs (the tag in a comment), not tags that can be moved.
  The host downloads it and runs `updates/check-release.mjs`, which stops at the first file
  whose attestation doesn't name that workflow, tag and commit (`gh attestation verify`; OBS's
  source by its pinned SHA-256 instead), then signs the installers; `publish.mjs` publishes only
  what the feeds name (with blockmaps and signatures), whatever else lies in the folder. So anyone can check an installer
  against the public source, and nothing built on the host is shipped. The app doesn't check
  attestations itself; it checks the release key's signature, which the host only adds after
  the attestations check out (Signed updates, above).
- **Turning updates off** (Settings → Desktop App → Update automatically, `autoUpdate` in
  `desktopSettings.js`, on by default): off, the app never looks by itself, not at launch (the
  splash just opens it) nor every 4 hours; only Settings → App version's "Check for updates"
  asks the feed, and what it finds is downloaded and offered as usual. Turning it back on looks
  at once. For people who build the app themselves to know what runs (the server would otherwise
  replace their build with the published one): `VOICAW_AUTO_UPDATE=off` at build time
  (`builder.config.js` writes `voicawAutoUpdate` into the packaged `package.json`) makes it off
  from the first launch.
- **Memory and start-up** (2026-11-24, branch `desktop-memory`): the user wanted a lighter,
  faster desktop app. A Rust frontend was considered and dropped (kept on branch `rust-client`):
  measured, an empty Electron window is already ~267 MB (PSS: main process ~90, GPU ~77,
  network ~29, zygotes ~29, renderer ~42), about 70% of the app's idle total, which only leaving
  Chromium could lower (a second, native client; Tauri's WebKitGTK has no WebRTC on Linux).
  So the app is slimmed inside Electron, measured with `e2e/desktopmemory.mjs` (the floor, then
  the app logged out, logged in, a DM open and started logged in, by process type, with when
  each helper process starts):
  - OPAQUE runs in a worker per login, sign-up or password check (client
    `services/opaqueSession.js`): its argon2id grew WebAssembly memory by ~70 MB, which
    WebAssembly never gives back; ending the worker does (the web app and Android gain too).
    The stretching parameters can't change: they decide the exportKey that opens key backups.
  - Listening for `devicechange` started Chromium's audio and video capture services at load
    (~40 MB, the audio one kept); `voice/voiceClient.js` now listens only while voices play.
  - The sounds' AudioContext is made by the first sound in the desktop app, not on the first
    click (`sounds.js`; `autoplayPolicy` set in `main.js`): making one starts the audio service
    (~24 MB), which stays until the app quits even once the context is closed. Browsers keep
    the first-click unlock (Safari on iPhones only starts sound inside one).
  - The main window loads behind the splash during the update check (Splash window above):
    with the check faked at 300 ms the app was on screen at ~630 ms instead of ~850, at 1 s at
    ~1260 instead of ~1580 (the page load, ~300 ms here, no longer comes after the check; a
    check from here takes 0.1–0.3 s, and `electron-updater` itself ~70 ms to load).
  - Less JavaScript at start (the page's code is held as source text twice, in Blink's memory
    cache and as V8's script strings, beside its compiled code): only the language in use is
    loaded (Translations in `docs/client.md`; −760 kB), and Settings, the developer portal,
    Guild Settings and the events dialogs load when first opened (`React.lazy` in `App.jsx`,
    `Sidebar.jsx`, `GuildSidebar.jsx`; −220 kB): ~3.4 MB → ~2.4 MB at start.
  - Measured on the dev host (Xvfb, unpackaged, so no update check): logged in and idle 459 →
    ~376 MB, started logged in 382 → ~361 MB, against the floor's 267.
  - What's left, looked at and kept: the renderer's ~75 MB over an empty page (a Chromium
    memory dump: V8 +28 MB, of which live objects ~17 (the emoji data, needed to draw any
    chat, ~1–2), malloc +20, the scripts' source +14, DOM +6, tiles +3: spread out, mostly
    proportional to the code); the main process's ~16 MB (by mapping: +11 anonymous, of which
    JS ~3; +4 of Electron's own code pages; the tray ~4 and its fonts ~1.5; spellcheck and
    notifications nothing; `protocol.js` keeps no files). The measuring scripts inject ~1 MB
    of their own (Playwright's utility script) into the page.
- **Not done yet:** screen share sound on macOS and
  Linux (Electron's loopback is Windows only), streaming videos (no
  service worker: they download whole on Play; `protocol.js` could serve them instead), code
  signing (Windows SmartScreen warns about unsigned installers). Notifications while the app
  isn't running aren't wanted (decided 2026-10-01).

## Android app (Capacitor)

`mobile/` wraps the client for Android (Capacitor 8, Java), like the desktop app, adding only
what a browser can't do: notifications and ringing while the app is closed, call buttons, and
keeping a call going with the screen off. Android can't run on this server either: the native
side has JUnit tests (`mobile/android/app/src/test/`, run by the build), `mobile/test/` checks
the packages agree, and `e2e/android.mjs` checks the page side in Chrome with a stand-in for the
native bridge. Check real behaviour on a phone.
- **Build** (`npm run dist:android`, README "Android app"): the client's Android build
  (`ANDROID=true vite build --mode android` into `build-android/`, with `notify.html` as a second
  page), `cap sync` copies it into the APK, Gradle runs in Docker (`mobile/dist-android.sh`,
  image from `mobile/Dockerfile`). Min Android 8.0.
- **Releases** (README "Android app"): versions follow the update site
  (`updates/publish-android.mjs next`: one higher than published), stamped into the build
  (`VOICAW_VERSION` → Gradle's versionName / versionCode X·10000 + Y·100 + Z, and the user agent
  in the config `cap sync` generated), never into tracked files. Signed with the release key
  (`mobile/make-release-key.sh`, `~/.voicaw-android-keys`, mounted read-only into the build;
  the same key forever, or phones refuse updates). Published as
  `updates.voicaw.com/android/voicaw-<version>.apk` (cached for good), `releases.json` and
  `voicaw.apk` (the newest; neither cached), but no longer offered anywhere (2026-10-06): only the
  copies already installed from there use them, to update themselves. New people get the app from
  Google Play's closed test (see Info site). Each release also builds the same version as the
  `play` flavour's App Bundle (`dist-android/voicaw-<version>-play.aab`, `bundlePlayRelease`,
  same key; README "Android app": Play uses our own signing key, so the two builds can replace
  each other). Android is released with the desktop app, as the same version:
  GitHub's release workflow builds both files unsigned and attests them, the host signs them
  (`mobile/sign-android.sh`, so the key never goes to GitHub), publishes the APK, adds it to the
  GitHub Release (anyone can check it's the attested build plus a signature, `apksigcopier
  compare`), uploads the bundle to Google Play's closed-testing track
  (`updates/publish-play.mjs`, the Play Developer API with a service account; by hand while
  there's no key) and pushes the `android-vX.Y.Z` tag. A release can also be built on the host
  (`mobile/dist-android.sh release`: built unsigned, then signed by `sign-android.sh` the same
  way, so the key never reaches Gradle or its plugins); desktop releases are `desktop-vX.Y.Z`.
  Signing runs in a container without the network; the build image's base is pinned by digest,
  the SDK tools zip by SHA-256 and the Gradle distribution by `distributionSha256Sum`.
- **Two builds** (Gradle flavours): `direct`, the APK above, which updates itself, and `play`,
  for Google Play, which mustn't (Play's rules: an app from Play updates only through Play, and
  the permission to install packages is restricted). The updater and that permission live only in
  `src/direct/`; `src/play/` has an `AppUpdater` that says it's unsupported. `dist-android.sh`
  builds `direct` and only compiles `play` (making Play's bundle comes with publishing there).
  Both are signed with the same key, so either can replace the other (README "Android app").
- **Updating itself** (`direct` only, `AppUpdater.java`, `UpdateStatusReceiver.java`; the page's
  side is `utils/appUpdate.js` `watchAndroidUpdates`): the app reads `releases.json`
  (`BuildConfig.UPDATE_URL`, `VOICAW_UPDATE_URL` at build time) when it starts, every 4 hours and
  on coming back after 30 minutes (still, once one is offered, so a newer release replaces it),
  and if its versionCode is higher, `UpdateBanner` and Settings → App Version offer it with its
  size; "Update" reads `releases.json` again, so it downloads the latest. Nothing is downloaded until the person taps Update (tens
  of MB, maybe on mobile data). Then the APK goes into the app's cache with its progress shown,
  and is checked against `releases.json` (size, SHA-256, file name) and the installed app (same
  package, that version, signed with the same key), then handed to Android's `PackageInstaller`.
  Android always asks the person to confirm (and the first time, to allow installs from Voicaw).
  Cancelled or failed, the banner offers it again. Installing closes the app, so the new version
  posts an "updated, tap to open" notification (`MY_PACKAGE_REPLACED`, only after an update the
  app started). The hash only catches a broken download, since it comes from the same server as
  the APK. What stops a swapped APK is Android refusing an update signed with another key; the
  app checks the signature first only to fail with a clear reason.
- **The page ships inside the app**: Capacitor serves the build at `https://localhost/` (in the
  API's `allowedOrigins`), so the code holding the keys is what was installed. No service worker
  (`main.jsx`; no streamed videos either, as in the desktop app). Backups are off
  (`allowBackup`, `data_extraction_rules.xml`): the page's storage holds the encryption keys.
  Back goes back in the app's history, and from the first page leaves the app running. Its
  user agent ends in `VoicawAndroid/<version>` (`appendUserAgent`, the same as `versionName`;
  a test checks), so Settings → Devices calls it "Voicaw Android app".
- **Bridge**: the `Voicaw` plugin (`VoicawPlugin.java` → `client/src/utils/android.js`
  `android`, null elsewhere): `checkNotifications` / `requestNotifications` (Android's
  permission; whether calls may ring full screen, which Android 14 lets people turn off; whether
  the build has Firebase), `getPushToken`, `setOngoing` / `clearOngoing`, `stopRinging`,
  `openSettings`, `checkForUpdate` / `installUpdate` (Updating itself), `setSystemBars`
  (System bars), `keepScreenOn` (while recording a voice message, see Voice messages in
  `docs/uploads.md`), `saveFileStart` / `saveFileAppend` / `saveFileFinish` / `saveFileCancel`
  (Saving files), `showToast`, `mediaAccess` / `requestMediaAccess` / `listMedia` /
  `mediaThumbnail` (the + panel's photos, `Media.java`, see The + panel in `docs/uploads.md`;
  `openSettings({ which: 'app' })` when photos were refused), `fetchPage` (a linked page for an
  encrypted chat's link preview, `PageFetch.java`; see Link previews in `docs/messages.md`),
  `releaseKeyboardContent` (Keyboard GIFs and stickers); events `navigate` (a
  tapped notification), `share` (Sharing to Voicaw), `keyboardContent` (Keyboard GIFs and
  stickers; not kept: no listener, the keyboard is told no), `callAction` (`answer` with a call id, `mute`, `unmute`, `hangUp`),
  `updateProgress` and `updateResult`, kept until the page listens, so a notification that
  started the app still counts (and `Layout`'s landing on /dm, opening the latest
  conversation, gives way to it; `e2e/notificationtap.mjs`). `hooks/useAndroidApp.js` (in
  `Layout`) is the page's side.
- **System bars** (`MainActivity` `keepClearOfSystemBars`): the page never goes under the status
  bar, the navigation bar, a camera cutout or the keyboard, on any Android version. The window
  is edge to edge (as Android 15+ makes every app targeting it), the app pads itself by the bars
  at the top and sides and by the keyboard or the navigation bar (whichever is taller) at the
  bottom, and the WebView is told of no insets at all, so `env(safe-area-inset-*)` is 0 there and
  the WebView simply shrinks for the keyboard, as Chrome does with `resizes-content`. Capacitor's
  own handling is off (`SystemBars.insetsHandling: "disable"`, a test checks): with a WebView
  140+ it draws the page under the status bar for the page to pad itself (the page doesn't:
  people's Android 15 phones had the chat header under the clock), and what it tells the page
  while the keyboard is up depends on the WebView's version (the likely cause of a gap people
  saw between the message box and the keyboard, 2026-10-06). What
  shows behind the bars is the theme's `--vc-bg-base`, with dark or light icons to match:
  `utils/theme.js` `applyTheme` calls `setSystemBars` (`android.js` `setAndroidSystemBars`), and
  `MainActivity` puts it back after every configuration change (Capacitor's SystemBars resets
  it to the system theme's, a rotation too).
- **Sharing to Voicaw** (built 2026-11-02, as Discord's): "Share" in another app (photos,
  videos, any file, text or a link) lists Voicaw (the manifest's `SEND` / `SEND_MULTIPLE`
  filters, `*/*`). `Share.java` reads the intent in `VoicawPlugin.handleOnNewIntent` (the
  intent that started the app too) and sends the page a `share` event, `{ files: [{ uri, name,
  type, size }], text, skipped }`, kept until the page listens (`useAndroidApp`, logged in only,
  so a share made logged out waits for the login). Files stay `content://` addresses (readable
  while the activity lives), read by the page through Capacitor's server only when sent, like
  the + panel's photos; `file://` and the app's own providers are refused (`Share.allowed`:
  another app could otherwise hand back Voicaw's own files, decrypted attachments included),
  as is anything past 10 files (one message's worth). A gallery address (`content://media/…`,
  not the photo picker's) is taken only from an app that may read photos or videos itself, or
  a system app (`Share.allowedShare`, since 2026-11-20): Voicaw may read every photo, so an app
  without that permission could otherwise put any photo on the share screen by its number. The
  sender is the system's referrer (`Share.sender`, never the intent's own `EXTRA_REFERRER`). The share screen
  (`components/ShareDialog.jsx`, from `Layout`'s `ShareHost`; the share waits in
  `services/shareService.js`, in memory, cleared by logging out) shows the pictures, a message
  box (the shared text in it), a search box and the chats from `hooks/useChatDestinations.js`
  (ForwardDialog's: notes, people and groups, guild text channels you may send in), the ones
  you last sent to first (`GET /recent-chats`, server `recentChats.js`: the newest message you
  sent in each DM, group you're still in and channel, worked out from the message tables with
  their sender indexes, nothing stored; `utils/chatDestinations.js` `orderByRecent`), several
  ticked at once. Send reads and uploads each file once (encrypted, as any attachment) and sends
  the same message to every chat picked from there (`services/chatSend.js`, the chats' own
  encryption and key checks: a contact whose key changed fails, to be checked in the chat;
  group DMs through `services/groupSend.js`, shared with `useGroupConversation`; link previews
  made as an open chat makes them). Guild channels say "Not encrypted". One that fails stays
  ticked with why, and Send again sends only those (same nonces, files not uploaded again).
  Sent to one chat, that chat opens; to several, a toast says so. `e2e/share.mjs` checks the
  page side. Not done yet: Direct Share (people in Android's own share sheet).
- **Keyboard GIFs and stickers** (built 2026-11-16): keyboards (Gboard, SwiftKey, Samsung's)
  only offer their GIF and sticker buttons to a box that says it takes pictures, and a WebView
  never says so, so they were greyed out. `VoicawWebView` (Capacitor's WebView, put in its place
  by the app's copy of Capacitor's layout, `res/layout/capacitor_bridge_layout_main.xml`) tells
  them every multi-line box (`contenteditable` and textareas: the WebView marks one-line boxes
  and passwords otherwise) takes `image/*` (GIF, PNG, WebP, JPEG named too, for keyboards that
  match by name). What the keyboard commits (`KeyboardContent.java`, on the WebView's input
  thread) is a `content://` file of the keyboard's, refused like a share's if it's ours
  (`Share.allowed`) or if the page isn't listening (logged out); the keyboard's leave to read it
  is held until the page says it has (`releaseKeyboardContent`, or after 5 minutes). The page
  (`services/keyboardContent.js`, from `useAndroidApp`) reads it through Capacitor's server as
  the + panel's photos, gives it an extension if it has none, and pastes it into the box that
  had focus as a pasted file: the message box attaches it (sent with Send, encrypted like any
  attachment), a document puts the picture in, anything else shows a toast. Gboard fetches its
  GIFs from Google's Tenor itself; the app only ever sees the file, never where it came from,
  and sends no link. In a browser, the web app can't change this: whether the buttons work is
  up to the browser's own connection to the keyboard (if it pastes the picture, the same paste
  handling takes it).
- **Saving files** (`Downloads.java`, `android.js` `saveToDownloads`, used by
  `utils/saveFile.js`): Android's WebView ignores `<a download>`, and the page's files
  (decrypted attachments, pictures, the recovery code) are `blob:` URLs no other app can read,
  so Download / Save sends the bytes to the app in 512 KB base64 pieces, written straight into
  the phone's Downloads folder (MediaStore on Android 10+, no permission; on 8 and 9 the folder
  itself, asking for `WRITE_EXTERNAL_STORAGE`, `maxSdkVersion` 28). Then (2026-10-29) a
  "Download complete" notification (channel Downloads, silent; `Notifications.showDownload`,
  its words from the page's translations: the file's name, "Tap to open it") opens the file in
  the app for its type when tapped, or the phone's Downloads if none takes it (the manifest
  `<queries>` VIEW `*/*`, so Android 11+ lets the app see them). A toast says so instead when
  notifications are off (or from an older APK, which ignores `notify`). "Open in new tab" on a
  `blob:` saves the file the same way and opens it in the app for its type, without a
  notification. Guilds' plain file links (https) still open in the phone's browser, which downloads them.
- **Notifications** (`PushService.java`, `Notifications.java`): Firebase Cloud Messaging, the
  only way to wake a closed Android app. The phone registers its FCM token with a 256-bit key
  it made (`PushCrypto.deviceKey`) as a push subscription (`{ endpoint: 'fcm:<token>', fcm:
  { token, key } }`, `/save-subscription`; `pushService.js` asks Android instead of the browser);
  `sendPushToUser` sends it the same payloads as web push through `server/fcm.js` (HTTP v1 API,
  service account in `FCM_SERVICE_ACCOUNT`), each sealed with that key (AES-256-GCM over
  deflated JSON) because FCM, unlike web push, doesn't encrypt to the device. Google sees when a
  phone gets something and its size, as with Chrome's web push. The words come from the app's
  hidden page (`NotifyRenderer.java` loads `notify.html` → `src/android/notifyPage.js` in an
  invisible WebView at the same origin, so the same storage): it runs the service worker's
  `notificationFromPush`, so DM and group previews are decrypted with the keys the app already
  keeps, the same previews setting applies, and nothing of the encryption is written twice. The
  push's own text if the page can't (8 s), except a reaction in an encrypted chat, dropped then
  (and whenever the page answers `skip`: a poll vote; see Reaction notifications in
  `docs/realtime.md`). Channels (each with its own sound in Android's
  settings): Messages, Mentions, Incoming calls, Missed calls, Ongoing call. One notification per
  conversation (its tag), cancelled by a `notification_clear` push once that chat is read on any
  device (reaction notifications once it's on screen) (see Clearing read chats in `docs/realtime.md`); silent while the app is in front (the
  page plays its sounds). The chats' notifications are one group (`Notifications.GROUP`) under a
  summary of the app's own (`updateSummary`, kept in step whenever one is shown or taken down and
  when the app comes to the front): tapping the collapsed group opens the newest one's chat.
  Ungrouped, Android bundled them itself once there were a few, under a summary that opens the
  launcher intent, so tapping the bundle opened whatever chat was last on screen (2026-12-06). A token
  Firebase drops is forgotten (`UNREGISTERED`); a new token is registered the next time the app
  opens. Every logout (`forgetLogin`) also sets a "logged out" flag in the app's private
  storage (`setAndroidLoggedOut`, `PushService.setLoggedOut`), and PushService drops every push
  unseen while it's set: a logout that couldn't reach the server leaves the token registered to
  that account (security audit, 2026-11-19). Registering the token for a login clears it.
- **Calls ringing**: a call's push carries `callId` and `ringing`. The phone rings with a
  CallStyle notification (Answer / Decline, the ringtone until it stops, 45 s at most) and a
  full-screen ringing screen over the lock screen (`IncomingCallActivity`: name, picture, two
  buttons; Answer asks to unlock first, so nothing of the app shows on the lock screen). Answer
  opens the app, which answers (`callClient.js` `answerWhenRinging`: asks the server, since the
  page may be just started or asleep with a dead socket; says so if the call is over). Answer
  and a notification's page (`voicaw.answer`, `voicaw.url`) are only taken from an intent
  carrying the app's own key (`IntentKey.java`: random, made once per install, put in by
  `Notifications.openApp`; since 2026-11-18): MainActivity is exported for the launcher and
  the share sheet, so any app could otherwise start it to answer a call with no tap; Decline is sent
  by the hidden page with the app's login, the app needn't open. The page itself doesn't ring
  when the phone does (`callClient.js`). Ringing stops on `call_stop` (the server sends it to
  Android apps only, `sendToAndroidApps`, when the call is answered or declined on another
  device, or they're out of it), on the "Missed call" push (which replaces it), or when the
  page sees the call stop ringing. Pushes come in any order and sometimes late, so the phone
  remembers calls that stopped (in `Notifications.java`, for two minutes) and a ringing push for one
  is dropped; a late one rings only for what's left of the 45 s (at least 10, the phone's
  clock may be off), and the ringing screen closes after 45 s even with no push. An Answer button is good for 75 s: Android
  hands the app's starting intent over again if it recreates the app later, which isn't
  someone answering.
- **Ringtone** (2026-12-04): calls ring with Voicaw's own tone, not the phone's default:
  `res/raw/ringtone.wav` is the app's Incoming ring (`soundList.js` `incomingRing`) drawn one
  repeat (3 s) long by `mobile/ringtone.mjs`, louder than in the page, and Android loops it
  (`FLAG_INSISTENT`). It's the "Incoming calls" channel's sound, and Android never lets an app
  change a channel's sound once made, so the channel's id became `calls_ringtone` and the old
  `calls` channel (the default ringtone) is deleted when channels are made: anyone who had
  changed that channel in Android's settings gets the defaults once. People can still pick
  another ringtone for the channel there. After changing the Incoming ring, run
  `node mobile/ringtone.mjs` (`mobile/test/ringtone.test.js` fails until the file matches).
- **Ongoing call** (`CallService.java`): while in a call or voice channel, a foreground service
  (microphone type, with a wake lock, and a high-performance Wi-Fi lock so Wi-Fi doesn't doze
  and drop the call's connection) keeps the app and its audio running with the screen off
  (not the camera: Android stops a camera in the background, so the page pauses yours while
  hidden, others seeing your picture until the app is back, and keeps the screen on while it's
  on, see Cameras in `docs/voice-and-calls.md`; the `CAMERA` permission is asked for by the WebView when you first turn
  yours on, and the camera isn't required to install);
  its notification shows what the voice bar shows (`utils/voiceTitle.js`) with Mute / Unmute and
  Hang up (Disconnect in a voice channel). Joining comes before Android's microphone question, and
  a microphone service can't start without that permission (Android 14+), nor from the background
  (12+): then it's started when the app is next resumed (`CallService.retry`), which the question closing also does. Refusing the
  microphone means no service, so that call stops with the screen off. Android crashes an app whose
  service stops before `startForeground`, so a call ending while it starts is stopped from
  `onStartCommand`.
- **Settings → Android App** (`AndroidAppSettings.jsx`): whether calls ring over the lock screen
  (a button to Android's setting when not), Android's notification settings, and Recent
  notifications: the last 20 pushes and what became of each (`PushLog.java`: shown, shown
  silently, ringing, channel off, couldn't open, the page couldn't word it, an error), only
  times and outcomes, to find where one got stuck without the phone's logs. The test
  notification (Settings → Notifications) always alerts, even with the app open.
- **Not done yet**: Google Play for everyone (it's a closed test, 2026-10-06), Bluetooth headset
  buttons and phone calls interrupting ours (Android's Telecom API), replying from a
  notification, the unread count on the icon, push to talk with the app in the background (the
  hold button needs it open; a hardware keyboard's key works while it's in front), screen
  sharing, iOS.

## Info site (voicaw.com)

The app is at app.voicaw.com; voicaw.com is a static info and download page (`website/`,
README "voicaw.com and app.voicaw.com"). `website/build.mjs` fills `website/src/index.html`'s
`{{PLACEHOLDERS}}` with the newest desktop version and installer links (from the update site's
`desktop/releases.json`, linking to updates.voicaw.com), so the page needs no script for them;
a small inline one offers the visitor's own system first, tells a home screen icon from
before the move that the app has moved, and sends the Android test's form.

**Look** (2026-10-16): plain and editorial rather than a template's centred hero and grid of
icon cards: a big left-aligned headline, real pictures of the app (`screenshot-desktop.png`
with `screenshot-phone.png` over its corner; phones see only the phone's), then sections
with their title on the left under a rule. Its type is Schibsted Grotesk (OFL), served from
voicaw.com itself (`schibsted-grotesk.woff2`), so no font service sees visitors; the docs and
policies share it through `style.css`. The pictures are taken by `e2e/portfolio.mjs`
(a made-up guild in the throwaway app; its `01-guild-chat.png` and `09-phone-guild-chat.png`):
run it again when the app's look changes.

**Android: Google Play's closed test** (2026-10-06). The Android row, and the button phone
visitors get first, lead to the page's `#android-test` section: how to join, links to the test's
opt-in page and the Play listing (`PLAY_TEST_URL`, `PLAY_URL` in `build.mjs`), and a form (Google
account email, optional name and note, a hidden field that catches bots) posting to
`/api/tester-requests` through voicaw.com's `/api/` (`server/routes/testerRequests.js`: no
account, 5 an hour per address (an IPv6 one by its /64), at most 50 new ones an hour from
everyone and 1000 waiting; the same email again while it's waiting or added changes nothing, so
nobody can rewrite someone else's name and note; admins are pushed at most once every 5
minutes for new ones, as for reports).
Admins see the requests in Settings → Admin → Android testers (live, over the websocket),
copy the waiting emails, add them to the test's tester list in the Play Console by hand, then
mark them added and remove them when done: Remove sets `removed_at`, moving the request to the
list's Show history (2026-10-22; `GET /admin/tester-requests/history`, last removed first, 50 a
page, each deletable for good with `DELETE /admin/tester-requests/history/:id`), forgotten a year
after removal. The same email asking again reopens its request as new. Nothing tells the person: Play lets them in once
they're on the list. When the app is open to everyone, link the card to Play and drop the form. `updates/publish.mjs` rebuilds it after publishing (not
for a try-out folder, unless `VOICAW_SITE_DIR` is set), so `desktop-release/release.sh` keeps it
current. nginx (`website/nginx/voicaw.com`) keeps voicaw.com's `/api/` (installed desktop apps,
older builds and copied webhook URLs use it) and redirects any other unknown path to the same
one on app.voicaw.com; `website/src/service-worker.js` replaces the old app's service worker
in browsers that installed it there, and removes itself. Keep the page's claims true to what
the app does (e.g. guilds aren't end-to-end encrypted).

The bot API's documentation (`/developers/docs/`, see `docs/bots.md`) is part of the site:
`website/src/developers/` holds a shared `template.html` (side menu, "On this page") and one
fragment per page, listed in `build.mjs` `DOCS` and written as `developers/docs/<slug>/index.html`
(nginx: `try_files $uri $uri/index.html @app`). Keep it true to `server/routes/botApi.js` and
`server/gateway.js` when they change.

**The theme guide** (`/themes/`, 2027-01-01; Custom themes in `docs/client.md`): one page,
`website/src/themes/index.html`. Its colour tables and the two starter files beside it
(`dark.voicaw-theme.json`, `light.voicaw-theme.json`) are made by `website/theme-colours.mjs` from the
app's `voicaw.css`, so the site is rebuilt after a change to Dark's or Light's colours.

**Policies** (`/privacy/`, `/terms/`, `/delete-account/`; Google Play needs all three, and the
privacy policy linked inside the app too: Settings → About): fragments in `website/src/legal/`
in a shared `template.html`, listed in `build.mjs` `LEGAL` with the date each last changed,
written as `<slug>/index.html` like the docs. Who runs Voicaw, the contact address, the governing
law and the minimum age are `LEGAL_FACTS` in `build.mjs`; while one is empty its pages show
"[… not set]" and the build warns. Every claim was checked against the code (2026-10-05): keep
them true (CLAUDE.md, Privacy policy). Logins forgotten after 30 days unused is
`auth.js` `startSessionCleanup` (hourly), which the policy relies on.

### Security headers

app.voicaw.com's nginx (`website/nginx/app.voicaw.com`, security audit 2026-11-19) sends, on
every answer: `Strict-Transport-Security` (a year: once a browser has been, it never asks over
plain http), `X-Frame-Options DENY` and `Content-Security-Policy: frame-ancestors 'none'` (no
other site can frame the app, so a bot invite or OAuth consent can't be clicked through in a
hidden frame), `X-Content-Type-Options nosniff` and `Referrer-Policy no-referrer` (the app's
addresses, which hold guild and channel ids, never reach other sites; YouTube's players need a
referrer, so their iframes ask for the origin themselves, `strict-origin-when-cross-origin`).
`index.html` and the app's routes are `no-cache`, so a new build shows at once. nginx drops the
server block's `add_header` lines in a location with its own, so those locations repeat them.
The page's own script policy is a `<meta>` (Content-Security-Policy in `docs/client.md`), which
can't say `frame-ancestors`; both apply. voicaw.com and updates.voicaw.com send the same HSTS
line. The desktop and Android apps don't go through nginx (their pages are their own files).
After changing one of these files, copy it to `/etc/nginx/sites-available/` and
`sudo nginx -t && sudo systemctl reload nginx` by hand.
