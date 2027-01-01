# The native app: plan and rules

A Voicaw desktop app written fully in Rust, without Electron, for Windows and Linux (decided
2026-12-24, `docs/decisions.md`). The browser and the Android app stay as they are. The Electron
app stays the released one until the user says the native one replaces it. What every feature must
do is in `PARITY.md` (900 KB: search it, never read it whole). The first tests and measurements
are in `native-test/README.md`.

Goals, in order: **safe, the same as today's app to use, fast, light.** Targets on the user's PC:
no skipped refreshes while scrolling a long chat; under half of Electron's memory with the same
chat open; the window in under a second. On the server (no graphics card) compare only with
earlier runs of the native app.

## Each turn of the loop

1. `git branch --show-current` must be `native-app`, in `/home/otto/git/voicaw-rust-client`. If
   there are uncommitted changes, they're the last turn's: finish or fix them first.
2. Read this file. Take the **first unticked step** below that isn't marked `blocked`.
3. Read the `PARITY.md` sections, `docs/` file and `docs/decisions.md` entries for it, then the
   JavaScript source. The source decides what's right, not the list.
4. Do one piece small enough to finish and check: one module or one screen part, not a whole
   step if it's big. Split a big step into lines under it here first.
5. Check it (below), update the `PARITY.md` rows and tick the step only when all of it is done.
6. Commit on `native-app`. Add a line to the Log below: what, how it was checked, numbers.
7. Go on with the next piece. Between pieces, use a short wake-up.

**Stop and leave a question** (under Questions, then take another step that doesn't depend on
it) for: anything that changes how keys, logins or encryption work or are stored; changing the
server or a message format; dropping or changing something people see; a paid or non-permissive
licence; a new outside service. Don't guess on these.

**Stop the loop** when only blocked steps are left, when the same piece has failed three
different ways, when the disk has under 40 GB free, or when something looks wrong with the host.
Say why.

**Pushing** (allowed 2026-12-24, only to build and test for Windows): `git push origin native-app`,
nothing else. Never `master`, another branch, a tag (a `desktop-v*` tag starts a release) or a
force push. The workflow only builds and tests: `contents: read`, no secrets, no releases, files
kept as artifacts for a few days, started by hand or by a change to the Windows call parts, since
Windows minutes can cost money. `desktop-release.yml` isn't changed.

**Nothing goes live, during the loop or when it ends**: no release, publishing, deploying, build
into `/opt` or `updates.voicaw.com`, pull request merge or restart. Nobody's desktop, Android or
web app may change. Releasing is the user's own step, later.

**Never**: merge into or move `master`; touch production, pm2, nginx, the real database or
`/home/otto/git/voicaw`; log in to the real server or a real account; change today's app to make
the port easier (a bug found in it goes under Questions); weaken a check to make it pass; log keys,
tokens or message text; name Discord in text people see.

If `master` has moved on, merge it **into** `native-app` before starting a new step, and add what
it changed to `PARITY.md`.

## How it's built

- `native/`: one Cargo workspace. `voicaw-sound` (microphone, speakers, the call's sound processing),
  `voicaw-screen` (pictures of a shared screen or window), `voicaw-camera` (the cameras there are, and one's pictures; `camera/try.sh` tries it with the kernel's
  pretend ones, in a virtual machine), `voicaw-pdf` (PDF pages; the program starts itself again with `--draw-pdf` to draw them),
  `voicaw-video` (the app's side of videos: opening them, and `Player`, which keeps sound and picture together) and `voicaw-decoder` (a program of its own beside the app: the
  only thing that uses FFmpeg, built by `ffmpeg/build.sh`), `voicaw-desktop` (what the app does outside its window: notifications, the tray, one app at a time), `voicaw-helper` (what PDFs and videos have in common:
  starting such a process, talking to it, its limits),
  `voicaw-client` (no interface: formats, encryption, storage,
  requests, websocket, state) and `voicaw-app` (the window, GPUI). `client/core` stays the shared
  crate, used natively here and as WebAssembly by the browser. Nothing in `voicaw-client` may
  depend on GPUI, so it can be tested without a window.
- One background runtime for network, disk and encryption. **Nothing slow on the window's
  thread.** Lists draw only what's on screen; pictures and video are decoded at the size shown,
  with a limit on the memory they keep.
- Cryptography from maintained libraries (RustCrypto, `opaque-ke`), never our own. Keys are wiped
  from memory after use (`zeroize`), never in `Debug` output. No `unsafe` in our code outside
  small, commented system calls.
- Reuse, don't copy by hand: the English, Russian, Japanese and Thai JSON files, the theme colours
  (generated from `voicaw.css`), Twemoji, sounds and icons all come from where they are today.
- Permissive licences only (MIT, Apache, BSD, ISC, MPL as a library), and FFmpeg (LGPL, Answered). GPL ones not, but for OBS's game capture files on Windows (Answered).
- Versions pinned in `Cargo.lock`; `cargo audit` or `cargo deny` clean.
- Errors are handled: no `unwrap` on anything from outside the program.

## Checking

Every piece: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test`
for the crates touched. At the end of a step: every native test, plus the client or server suites
if anything of theirs changed.

- **Formats and encryption:** test vectors both ways. A script runs today's JavaScript to make
  files that Rust must read, and JavaScript must read what Rust makes. Include damaged and wrong
  key cases, which must be refused.
- **Server behaviour:** against the throwaway server (`e2e/serve.mjs`, ports in `e2e/README.md`),
  with today's app in Chrome as the other person.
- **Screens:** the real window under Xvfb with real input (`native/compare/drive.mjs`), and **look at
  the picture**, beside today's app in the same state. All six themes for new parts.
- **Speed:** time and memory for anything touching the chat list, search, pictures or start-up,
  written in the Log. A piece that makes it clearly worse isn't finished.
- **Windows:** the .exe must still build (`native-test/build-windows.sh` shows how). It can't be
  run here, so say "built, not run".

The host has 4 cores and 16 GB shared with other work: `-j 3`, `nice`, one build at a time, a fast
build profile while working (no LTO), and clear out old `target/` folders of this project. Stop
only processes you started, by PID.

## Speed and tidiness

- A1 also makes `native/bench.py`, and later steps add to it: start to first frame, start to a
  usable chat, opening a chat, a key press to it showing, scrolling 10,000 messages, search, memory
  at rest and after an hour's use, processor use when idle (should be about none). Results go in
  `native/BENCH.md` with the commit.
- Run it at the end of every step. **More than 10% worse than the best so far: find out why and fix
  it before the next step**, or write in the Log why it's worth it.
- Measure before making something complicated for speed; take the simplest design that's fast.
- No shortcuts left behind: no `TODO`, stand-in, copied code, dead code or switched-off test in a
  ticked step. If something has to wait, it's an unticked line under Steps.
- **At the end of each section (A to E), a review step** before the next one: reread the section's
  code as a whole, simplify it, remove what's unused (crates too), fix weak structure while it's
  still cheap, check every test and measurement again, and write what was found in the Log.
- After D5 and at the end of E, the user runs it on their PC: the server can't show real smoothness.

## Steps

### A. Ground
- [x] A1 `native/` workspace, the two crates, build profiles, a script that runs every check.
- [x] A2 The Windows build of the empty app, without `native-test`'s hand-made pieces.
- [x] A3 Generated theme colours for all six themes, translations with plurals, icons, fonts,
      Twemoji (emoji drawn as today's, not the system's).
  - [x] Translations: every string in the program, sorted at build time, nothing to load.
  - [x] Theme colours generated from `voicaw.css`, for all six themes.
  - [x] The app's font, the icons, and emoji as Twemoji.
- [x] A4 A way to drive and photograph the window, and today's app beside it.
- [x] A5 The test vector script, with vectors for every format in `docs/auth-and-encryption.md`,
      `docs/group-dms.md` and `docs/post-quantum.md`.

### B. The parts that could sink it: small trials, before building on them
- [x] B1 The message box: emoji and mention pills inside the text, bold and the like while typing,
      undo, paste, spellcheck underlines, an input method (Japanese, Thai).
  - [x] What it holds and how it's edited, without a window: objects in the text, undo, composing,
        pasting, deleting by word, the preview of markdown (`voicaw-client`, `editor`).
  - [x] Text on screen: our own layout over GPUI's shaping (lines broken by ICU, Thai too; mention
        pills and custom emoji inside the line; backgrounds, spoilers), which the message list uses too.
  - [x] The box itself: cursor, selection, mouse, keys, clipboard, input method (tried with a real one).
  - [x] Spellcheck underlines, and measured: a key press to it showing, in a long message.
- [x] B2 Call sound on Linux: microphone, speakers, choosing devices, echo cancelling, and today's
      noise suppression.
  - [x] The chain without devices (`native/sound`): gate, RNNoise, DeepFilterNet, echo cancelling, compared
        with today's.
  - [x] Microphone, speakers and choosing devices on PulseAudio and PipeWire (`compare/sound.py`).
  - [x] Closing on ALSA can't hang, the whole of `check.sh` and `check-windows.sh`, PARITY.md.
- [x] B3 Encrypted video files playing while they download.
  - [x] Reading an encrypted file while it downloads, only the parts asked for (`voicaw-client`, `attachment`).
  - [x] Taking the file apart, decoding, with the graphics card where it can (`native/video`, `native/decoder`).
  - [x] Playing in the window: sound and picture together, seeking, pausing, two sizes (`Player`, `app/src/video.rs`).
- [x] B4 PDF pages drawn natively.
  - [x] Pages drawn (`native/pdf`, `hayro`) in a process of their own, with the computer's fonts, passwords,
        and limits on time and memory.
  - [x] What's on a page besides its picture: its text and where it is (selecting, finding), links, contents.
  - [x] In the window: scrolling a long PDF, sharp at every zoom, only what's near the screen drawn; measured.
- [x] B5 Notifications, tray icon, global shortcuts, on Linux and Windows.
  - [x] Notifications with a picture, one about each chat, taken down when it's read (`native/desktop`).
  - [x] The tray, what's unread on it and the taskbar, closing the window to it and opening it again, starting
        hidden, and one app at a time (`desktop/src/tray.rs`, `only.rs`, `app/src/shell.rs`).
  - [x] Shortcuts while another app is used, and holding a key for push to talk (`desktop/src/keyboard.rs`,
        `keys.rs`).
- [x] B6 (built by GitHub, see Pushing) sound, noise suppression and screen sharing on Windows.
  - [x] Microphone, speakers and choosing devices (`sound/src/wasapi.rs`), and what one program or all but ours
        play, for sharing (`shared.rs`); on real Windows too (`sound/tests/others.rs`).
  - [x] The pictures of a screen or a window (`native/screen`), without slowing it, and how long each takes.
  - [x] LiveKit's library built into the program on Windows (`native/call`), sending such a picture and sound to a call.
- [x] B7 What GPUI can't do that we need, each with a way round it or a question.
  - [x] Right-to-left text, on several rows and mixed with other text (`app/src/rich_text.rs`, `Directions` in
        `client/src/segment`). Thai's line breaks: ours there too; GPUI's own text (names, buttons) still has none
        ("No segmentation model"), so Thai that can wrap is drawn with `RichText`.
  - [x] Screen readers: GPUI has AccessKit, and the message box tells of itself (`app/src/message_box/spoken.rs`).
        Every control made from now on gets a role and a name (`.role`, `.aria_label`), and a message its text.
  - [x] The same on Windows (`app/examples/spoken.rs`), on GitHub.
  - [x] Several windows, and the overlay: over a game, see-through, clicks going through it, never focused; unlocked
        it's another window over the whole screen (`app/src/overlay.rs`, `desktop/src/over.rs`, `compare/overlay.py`).
  - [x] The same on Windows (`windows/overlay.ps1`), on GitHub.
  - [x] An input method on X11 that starts late, fails or restarts is used again (gpui#124), and its text can't crash
        the app (gpui#831): `patched/README.md`.
  - [x] On X11 it doesn't wake with nothing to draw (was 0.4-0.7% of a core, now 0.0%).

### C. Without a window: `voicaw-client`
- [x] C1 Formats and encryption (PARITY phase 2), passing every vector.
- [x] C2 Registering and logging in with OPAQUE, two-factor, the login kept safely.
- [x] C3 Keys kept on this device (Answered, below).
- [x] C4 Requests and errors, then the websocket with reconnecting (phases 2 and 3).
- [x] C5 Contacts' keys and pins; reading and sending DMs, notes and groups (phase 10's logic).
- [x] C6 The encrypted copy on disk and search, faster than today's; permissions and settings
      (the theme chosen, and October's and December's switching themselves on, `utils/theme.js`).

### D. The first usable app
- [x] D1 The window: title bar, sidebar, menus, dialogs, toasts, errors, tooltips (phase 5).
  - [x] The theme and language of the whole window, from Settings and the system (`app/src/look.rs`: `cx.colours()`,
        `cx.t("...")`; a test finds every key in the code); its own title bar and edges (`title_bar.rs`, `frame.rs`).
        Back, forward and the page's title come with the layout, the inbox with D5's notifications.
  - [x] Menus with submenus (`app/src/menu.rs`: `menu::open(label, menu::at(position), entries, window, cx)`), and tooltips
        (`.tooltip(tip(words))`). The rows of quick reactions above a message's come with the messages.
  - [x] Dialogs (`app/src/dialog.rs`: `dialog::open`, with `body` and `actions`), asking before something's done
        (`dialog::ask(Question::new(title, message, button), does, window, cx)`), and buttons (`button.rs`).
  - [x] Errors: `voicaw_client::problem::Problem` says any of them; `app/src/failed.rs` (`Failed::pane`, `Failed::list`),
        `ui::trouble` on a form, `toast::error`, and `connection.rs` (`Connection`: whether the server's reached; `Strip`).
        Whoever starts the app calls `Connection::follow(server)` and `set_live`; the strip goes at the top of the page's
        column with the layout; logging out clears the toasts (`Toasts::clear`).
  - [x] Less motion, when the system asks for it (`voicaw_desktop::motion`, `look::check_motion`).
  - [x] The layout (`app/src/layout.rs`: `Layout::new(shows, cx)`, where `shows` gives each route's `Shown`: its page, the
        list beside the rail and what's under that), the rail (`rail.rs`: the bird and the mark at its side; `item` is for the
        guilds too), and which page is open (`pages.rs`: `pages::go(Route::Friends, cx)`, back, forward, the title).
        Whoever logs in calls `Pages::start`, whoever logs out `Pages::clear`. Pages that are closed are made again when
        they're gone back to, unless `shows` keeps them.
  - [x] One scrollbar, and how the wheel scrolls (`app/src/scroll.rs`: `scrolls(id, &handle, Bar::Page, content, window, cx)`
        for what the toolkit lays out, `around` for what draws itself, given a `Place`). A notch glides, as far and as long
        as in Chrome. D3's list of messages needs `Scrolled` for GPUI's `ListState`.
- [x] D2 Login, sign-up and the pages before the app (phase 6).
  - [x] What forms are made of (`app/src/form.rs`): `field(Field::Line / Lines / Secret, ..)` with `framed` round it, `Check` (its words may
        have links), `Kind::Underlined` buttons. A field is the message box with `voicaw_client::editor::Field` set, so it has the
        same keys, input methods, selecting and screen reader support. A password shows dots, and isn't copied, undone, told to
        an input method or kept in memory (what the toolkit and the system keep of a key press can't be wiped).
  - [x] Who's logged in (`app/src/session.rs`): the kept login at the start, off the window's thread and after the first picture; the
        profile, asked again while the server's silent; its config; every renewed login kept (`Server::logins`); logging
        out, also when told to by the server.
  - [x] Logging in, two-factor, a forgotten password, a recovery code shown and kept, signing up in every mode, another server.
  - [x] What comes before the app: the terms, waiting for approval, a locked keyring, the server not answering.
  - [x] The lines at the top once logged in: no recovery code yet, wrong two-factor codes. (Allowing notifications: a
        browser's matter.)
- [x] D3 The message list: loading history, jumping, unread line, formatting (phase 8).
      Scrolling by moving the mouse after a press of its middle button, as Chrome has on Windows (`scroll.rs`).
      Times as Settings has them (`utils/dateFormat.js`), also for an error's Details, which are `2026-12-25 17:11:02` so far.
      `Chat::kept_page` has a chat at once, before the server's answered: show that first. `Chat::follow` keeps it, half
      a second after the last change. Each event is only heard once the one before it's been applied (`Chat::hear`).
  - [x] What a message's text is: markdown with today's own rules, mentions, times, emoji (`voicaw-client`, `formatted`).
  - [x] Drawing it: words in all their styles, quotes, lists, code, spoilers, links, mentions, emoji (`message_text`).
  - [x] Dates and times as Settings has them (`dateFormat.js`), and times in messages that go on counting ("in 7 hours").
  - [x] Code blocks: their colours (highlight.js's own rules, so that they're the same), copying, a bar to scroll sideways.
  - [x] Selecting text, over several messages too, and copying it.
  - [x] Tab to links and spoilers; what a screen reader reads.
        A bare link to a channel drawn as its mention (`parseChannelLink`), links to the app's own pages opened in it.
  - [x] Which rows there are: what goes on with the one above, day lines, and what changed since (`chat::rows`, `chat::steps`).
  - [x] How a row looks: picture, name, time (also under the pointer), both displays, "edited", pins, warnings, day lines.
        Several at once can be selected (`Said`), with names and times as today's copies them.
  - [x] The list: only what's on screen is drawn (`app/src/column.rs`: GPUI's `ListState` takes what it hasn't measured as
        nothing high), staying at the end, older ones put above without a jump, scrolling while something's selected.
  - [x] What's in it: what's kept shown first, then the newest, older ones as they're neared, and what's told of it live.
  - [x] The line where what's new starts, jumping to a message, what an answer answers above it, "(edited)". (The bar "Jump to
        present" is only where a page around a message is loaded, which is guilds: E3.)
  - [x] What's told of between messages (calls, pins, what came of a poll, who came to a group and who left), and reactions.
  - [x] Polls, with their votes; forwards (shown; what's done with them is D4/D5).
  - [x] Previews of links (`Embed`), with their pictures (`app/src/pictures`). Invites' and events' cards come with guilds (E3).
  - [x] Attachments: pictures and their spoilers, GIFs, books and PDFs with their fronts, other files, saving them.
  - [x] Voice messages: played in the message, with their waveform (`VoiceMessage.jsx`). Recording them is D4.
  - [x] Videos in a message (`VideoPlayer.jsx`): the poster, playing it there, and spoilers; the rest of its controls is E1.
        Also links' own videos (`Preview::Video`, a card's `video`).
  - [x] AVIF pictures, which `voicaw-decoder` reads.
- [x] D4 The message box and sending, editing, replying, reactions, emoji picker (phases 4 and 8).
  - [x] Sending from an open chat; what couldn't be sent, with Retry and Delete.
  - [x] The composer (`Composer.jsx`): the box with what's answered and errors over it, its buttons, Enter and Escape, what was
        typed kept per chat (`draftStore.js`), who's typing and telling so, reading only what's kept. The + and the emoji
        button do nothing yet: their menu and picker come with what's in them, below.
  - [x] Editing in place, a message's menu and buttons, copying it, what it said before, deleting (after asking), pinning.
        Its suggestions come with the emoji picker, editing a poll with polls, "Report" and what's guilds' own with those.
  - [x] Forwarding (`ForwardDialog.jsx`, `forwardStore.js`): the menu's and the button, what waits in the composer.
  - [x] Reactions: pressing one, who it was under the pointer, all of them (`ReactionsDialog`), those used most beside a message
        and in its menu; which emoji there are and how often each is used (`client/src/emoji`).
  - [x] The emoji picker (`EmojiPicker.jsx`), for the box and, by the "+" of reactions and "Add Reaction", for a message.
  - [x] Suggestions while typing (`EditorSuggestions`, `useEditorSuggestions.js`, `timePhrase.js`), in the edit box too; a
        typed `:name:` becoming its emoji.
  - [x] Attachments to send, 1: encrypting and uploading them (`attachmentUpload.js`), no window yet.
  - [x] Attachments to send, 2: what's read from a file when it's attached (`mediaDimensions.js`, `pdfPreview.js`, `fileTypeFromName.js`):
        its type, size, length, a smaller picture, a video's still, a PDF's first page.
  - [x] A book's cover (`epubCover.js`): a `.zip` read in place (`utils/zip.js`) and a book's package (`epubPackage.js`), which its
        reader (E1) needs too.
  - [x] Attachments to send, 3: what a chat knows of them, without the window: held with what's typed (`draftStore.js`), how long the
        message will be with their addresses, uploaded with how far they are, and sent again without uploading twice
        (`client/src/chat/files.rs`).
  - [x] Attachments to send, 4: in the box: picked, pasted or dropped (`useFileDrop.js`, `FileDropOverlay.jsx`), too big ones refused
        (`largest_file`), their tray (`AttachmentTray.jsx`), spoilers, how far they are (`Chat::uploaded`), the message shown from
        its files while they go (`Message::files`, `Address::here`) and not fetched after (`keep_sent`); the + menu, with only
        "Upload a file" until the steps below add theirs. A picture in the tray opens once there's a viewer (E).
  - [x] Voice messages: recording and sending them (`VoiceRecorder.jsx`, `voiceMessage.js`).
  - [x] The GIF picker (`GifPicker.jsx`), in the emoji picker of the box.
  - [x] Previews of links in what's sent (`linkPreviewService.js`).
  - [x] Polls: voting, answers of anybody's, ending one, who voted.
  - [x] Making and editing a poll (`PollDialog.jsx`).
  - [x] The timestamps dialog (`TimestampDialog.jsx`).
  - [x] Right click in a text box: corrections, your own dictionary, the clipboard, spellcheck on or off (`PageMenus.jsx`'s text part).
  - [x] The rest of the box: dragging selected text to move it, or copy it with Ctrl.
  - [x] YouTube videos play in the message (Answered), as `UrlPreviews.jsx` has them: YouTube's own player in a web view, for now
        only a picture that opens the browser. A small trial first, on both systems: does the player scroll with the list, get
        cut off at its edges and stay under menus and dialogs, and what does it cost in memory? WebView2 on Windows, WebKitGTK
        on Linux, in a process of its own that's only there while a player is, and never slows the start. It gets only YouTube's address:
        nothing of ours, no keys, no login. The privacy setting goes as today. E8's installers need the web view.
    - [x] The trial on Linux: a window of WebKitGTK's kept out of sight, its frames drawn by us, clicks passed on (Log, 2026-12-30).
    - [x] The helper for it on Linux (`web`, a crate of its own; the library loaded when it's first needed, never linked), with its test: a
          page of the test's own with a video in it, not YouTube.
    - [x] The same on Windows (`web/src/webview2`): WebView2 in a window out of sight, whose pictures are taken as `screen` takes a
          window's; GitHub's run of `web/tests/web.rs` tries it there.
    - [x] In the message, on Linux: `YouTubeEmbed`, its placeholder, full screen (a window of its own), keys, sound going on while it's
          scrolled away as today, one that's gone ending its process; without a web view, the picture that opens the browser, as before.

      Reactions are only shown so far: pressing one, the "+", who it was under the pointer and all of them (`ReactionsDialog`).
      Polls: `Target::Vote`, `EndPoll` (after asking) and `Voters` (who chose what, `PollVoters`) are only told so far; adding an
      answer, taking one out, and not pressing twice while a vote is on its way are still to do.
      `message_box` `Around` is given how times are written (`utils/dateFormat.js`), emoji pictures and
      cleaned links (`linkRules.js`).
- [x] D5 DMs, friends, notes and groups complete (phase 10). **Then tell the user it can be tried.**
      On logging in: `Used::new`, and `OwnWords::new` given to `Spelling::set_words`; both hear all news. On logging out: `set_words(None)`.
      `notices::NoRecoveryCode` goes under a direct message's header, on top of the page without one; its button, and the wrong
      codes' one, go to their part of Settings once there is one (E).
      Ask them to try a 1080p60 and a 4K video at full size too: on Windows the picture is copied from the graphics card whole
      (FFmpeg's own scaling there also takes in rows below the picture), which can't be measured here.
  - [x] Who there is and what's going on with them (`voicaw_client::directory`): people, friends, blocks, who's here, groups with
        their names, bots' chats, pins and mutes, what's unread. `Directory::take` has the server's lists, `hear` the news.
  - [x] It in the app: made on logging in with `Chats`, `Used` and `OwnWords`, following the news, gone on logging out.
        "Last seen 5 minutes ago" says "yesterday" as well (`Dates::last_seen`).
  - [x] The list of conversations beside the rail, with Friends and Notes above it, and who's logged in under it.
        Muting and deafening with E2, what waits for an admin on the gear with E5.
  - [x] The menu of whoever's logged in, from their picture under the list (`UserMenu.jsx`): custom status, Copy User ID, Log out.
        Edit Profile, which their picture and names open too, comes with the full profile (E5, `user_menu.rs`).
  - [x] A direct message's page: its header, a changed key, somebody who's blocked or gone; notes. Its call button comes with E2,
        pins, searching and safety numbers with their lines below, cards of people with E5, the question about notifications with E6.
  - [x] Pasted links without their tracking (`client/src/links.rs`), once `privacy.clean_links` is on. Its setting is E5's, which
        also has to ask for the newest list at once when it's turned on.
  - [x] A conversation's menu (`DmMenu.jsx`): read, pin, mute, block, report, copying the id; a direct message can be reported too.
        The rail's unread chats. Its call comes with E2, what admins can do to somebody (`adminItems`) with E5.
  - [x] Friends (`Friends.jsx`): the four lists, asking, answering, taking away; the menu of somebody (`personMenu.js`), so far
        only there. On people in messages it comes with their cards (E5), as do admins' items; guilds' with E3.
  - [x] Groups: their page, making one, who's in it, its name and picture, leaving, reporting in one. A member's card opens with E5,
        the call comes with E2. `cropper.rs`, `form_dialog.rs`, `people_picker.rs` and `slider.rs` are for the rest of the app too.
  - [x] Pinned messages.
  - [x] Searching a chat.
  - [x] Safety numbers (whether they're shown is E5's setting). Where the app starts, and a chat that's gone; a guild that's gone
        comes with E3.
  - [x] Bots' chats. What a bot sends besides text (`message_text/panel.rs`, `enclosed.rs`) is for guilds' webhooks too (E3).

### E. Everything else
- [x] E1 Attachments, pictures, video, voice messages, the readers (phase 7).
      Piece by piece:
      - [x] Pictures by themselves, and their menu (`app/src/viewer`, `picture_menu.rs`).
      - [x] Saving: that it's saved, and what can be done with it (`app/src/saved.rs`).
      - [x] Videos: the controls and full screen (`app/src/film`).
      - [x] Videos: the corner and a window of its own (`app/src/film/away.rs`, `film/window.rs`).
      - [x] The PDF reader (`app/src/pdf/reader.rs`).
      - [x] The book reader (`app/src/epub`, on `client/src/book`).
      - [x] The rest of phase 7 of `PARITY.md`: each row that's still open says which step it comes with.
      `frame::open_over` shows something as large as the window (`Over`): the readers are such too. `Target::Document` opens them. Whatever saves a file asks
      with `file_dialog.rs` and then tells `saved::add`.
      Videos: `app/src/clip.rs` is what a message shows of one, `app/src/film` what plays, with its controls: an entity that's
      shown wherever it is (`is_away`), so the corner and the window of its own only have to show it. The sender's own, before it's sent, comes with sending (D4).
      What the readers share is in `app/src/reader.rs`. PDFs: no touch yet (no pinching on a screen).
- [ ] E2 Calls and voice channels, screen sharing, cameras (phase 9).
      The screen stays on during a call, and while a voice message is recorded (`desktop/src/awake.rs`); that uses
      the system's microphone until Settings has one to choose (`Recorder::new` in `app/src/recorder.rs`).
      `native/call` joins, sends and receives, and says `NotEncrypted` when someone in a call sends without its key: the
      call is to be left then, as `onUnencrypted` does in `voiceClient.js`.
      Piece by piece:
      - [x] `native/call`: muting, who's speaking (`speaking.js`), cameras, which size of a picture to receive, one lost and joined again
            (`rejoin.js`). And a way for `check-windows.sh` to compile the app without LiveKit's library.
      - [x] What a call is, without a window (`callClient.js`, `voiceClient.js`), in `native/client`: ringing, answering, hanging up, muted and
            deafened, keys, and leaving when somebody sends without theirs. Against today's server and today's app.
            `Calls` gives out `Order`s (enter this room, leave) and is told what came of it (`Calls::tell`): the app is to do that with
            `voicaw-call`, in the order they come, a later one taking the place of those before. `Home` has to make it and let it `hear`.
      - [x] The microphone on its way into a call, and the app doing what `Calls` orders: the chain (`voiceChain.js`, `noiseStages.js`), push to talk, the screen kept on.
            `app/src/calling`: `Home::calling` has it, `Calling::calls` is what to press, `Calling::now` what to show (who's there, who's
            talking, why there's no microphone). Muting is a setting (`Settings::muting`), and so is everything about the sound (`Settings::voice`).
      - [x] A call with somebody (today's app in Chrome at the other end, heard both ways): being called, the panel over the chat, the bar over the user's panel, how loud each one is
            (`calling/mix.rs` plays everybody together), what goes wrong said (`Trouble`), and the sounds: ringing, joining, muting, the key held to talk.
            In `app/src/calling`: `panel.rs`, `bar.rs`, `ringing.rs` (a group's call too), `volume.rs`, `controls.rs`. `app/src/sounds.rs` plays the app's
            sounds: `play` once, `ring` until told otherwise. The message sound comes with E6, choosing sounds with E5.
      - [x] A group's call: in the same `calling/panel.rs`, from outside (who's in it, and the way in) and inside. One that went on before the
            app started is told of whenever the group is fetched (`Chats::tell_calls`, `State::note`).
      - [x] Others' screens and cameras, without a window: only what's wanted comes (`Wishes::watching` and `cameras`), each picture made as large as
            it's shown (`calling/sight.rs`, in `Now::sights`), a screen's sound with its own volume (`Settings::stream_volumes`), which
            size comes (`view_quality`), what's looked at (`calling/looking.rs`), and the others told whose screen that is.
      - [x] The same on the page: cameras in place of pictures, the stage with its bar, zoomed, over all of the screen, Watch Stream, who else watches.
            Somebody's screen opens by itself in a call with them. A camera that isn't shown any more is only let go a moment later
            (`calling/show.rs`, `stage.rs`, `stage_bar.rs`, `streams.rs`; full screen is `full.rs`, for videos too).
      - [x] And away from it: in the corner (with videos: first come, first served), in a window (`calling/elsewhere.rs`; `corner_slot.rs` and
            `own_window.rs`, for videos too).
      - [x] One's own camera, without a window: which there are and their pictures (`native/camera`: V4L2, Media Foundation), sent to the call in
            its three sizes and seen by ourselves as in a mirror (`calling/camera.rs`, `Wishes::camera`, `Now::has_camera`), another one chosen, one
            that's gone, and why there's none (`Now::camera_trouble`).
      - [x] The same in the window: its button under the list and in the call (`calling/controls.rs`), ourselves among the cameras, large and in a
            window too, but never in the corner, and what went wrong.
      - [x] Pictures of a screen or a window on Linux with X11, as `native/screen` has them on Windows: which there are, the pointer in them, no
            more often than asked, only when something changed (`screen/src/x11`, `screen/tests/x11.rs`).
      - [x] The same on Wayland: the portal's own dialog asks which (`desktop/src/screen.rs`), and PipeWire, loaded only then, brings the pictures
            (`screen/src/pipewire`, `compare/asked.py`).
      - [x] One's own screen or a window, without a window: sent into the call as large and as often as chosen and as the server allows
            (`client/src/streaming.rs`, `app/src/calling/screen.rs`).
      - [x] The same in the window: its button, choosing what and how (`calling/screen_picker.rs`, small pictures by `looks` in
            `voicaw-screen`), ourselves as Live, stopping.
      - [x] With its sound, never with the app's own: a window's program's on Windows, or all others' (`sound/src/others.rs`,
            `Call::share_sound`).
      - [x] Games on Windows, as `electron/game-capture` does (Answered): which games of Steam's are being played (`desktop/src/games.rs`).
      - [x] Their pictures, by `voicaw-capture.exe` (ours, `electron/game-capture/helper`) with OBS's own files, unmodified, beside the program:
            in place of the window's in the same share, or the window's if it can't be, with why. The Games tab. GitHub's build makes and
            fetches the files. Games that say themselves what they are (Rich Presence) join the list with E6.
      Voice channels' pages, the soundboard and Watch Together come with guilds (E3), the overlay with E6, the microphone's test with E5.
- [ ] E3 Guilds: text channels, members, roles, settings (phase 12).
      Voice channels' pages, the soundboard and Watch Together (phase 9's rows for guilds) are pieces of it as well. A guild's page is opened by
      `Route::Guild`, its name and picture go in the title bar (`Pages::title`).
      Piece by piece:
      - [x] The guilds without a window (`client/src/guilds`): what's in them, unread and muted, who's in voice, folders and dragging them.
      - [x] They're in the app (`Home` asks and hears) and on the rail: pictures, pills, mentions, the speaker, folders opened and closed, the title bar.
      - [x] The rail's menus and dialogs: a guild's and a folder's, + to make or join one, inviting, dragging.
      - [x] The list of channels: categories, threads, who's in voice, what's unread; its menus, muting and notification levels.
      - A text channel (`useChannel.js`), in pieces:
        - [x] Without a window (`With::Channel` in `client/src/chat`): its messages in order of time, going to one from long ago, writing, changing,
              reacting, pinning, polls that hide their votes, webhooks' names, the server's previews.
        - [x] Its page (`app/src/channel.rs`): reading and writing, its header and muting, webhooks' and bots' names, names in their roles' colours,
              what one may do there, coming back to the newest, forwarding into channels, reporting.
        - [x] Previews of GIF sites (`gifv`), and removing previews (`canRemovePreviews`, `ChatPane.jsx`).
        - [x] Mentions of people, roles, channels and everyone, drawn and suggested; guilds' own emoji.
      - Members and bots, in pieces:
        - [x] The list of members, and making somebody the owner, kicking and banning (`app/src/members.rs`).
        - [x] A member's card: who they are, what they do, their level and roles; opened from messages too, with a webhook's.
        - [x] What bots send: buttons, selects and forms, whose command they answer, that they're thinking, and what's said to one person.
        - [x] Bots' commands: with "/" in the message box, and Apps in a message's menu and on a member's card.
      - Threads and searching, in pieces:
        - [x] Threads: beside their channel and in full view, starting one, their list, the line under a message, and what can be done with one.
        - [x] Searching a guild.
      - Making and changing channels and categories, in pieces:
        - [x] Making, changing, copying and deleting them, from the guild's menu, their own and the gear beside a channel.
        - [x] Who may do what in one: its permissions, and a category's.
        - [x] A channel's webhooks.
        - [x] Dragging them to another place or category.
      - Voice channels, in pieces:
        - [x] Being in one: joining and leaving, the bar over one's own name, who's in it and talking in the list, coming back after a lost connection.
        - [x] Its page: everybody as tiles, cameras and screens, its buttons.
        - [x] Its text chat, beside it and by itself, and the bar's button for it.
        - [x] Moving people to another, by dragging them (today's app has no menu for it, nor anything else to do with them there).
      - The soundboard and Watch Together, in pieces:
        - [x] The soundboard: its button and panel, hearing what's played and join sounds, the emoji on somebody's tile.
        - [x] Watch Together: the party on a voice channel's page, its player and its button, in step with the others.
        - [x] What's added to it: links, YouTube's search, the queue and what happened.
        - [x] The guild's media server: searching it, its shows' episodes and its links.
        - [x] Playing the media server's videos in step.
        - [x] It in the corner and in a window of its own.
      - What `master` gained on 2026-12-31, in chats that are ported already:
        - [x] Sounds sent as files: their player, and files on a line of their own.
        - [x] A chat is read only while the app is in front; how long the computer has had no input, so that phones stay quiet (its setting: E5).
      - Guild Settings (members have no page of their own: what's done with them is in the member list and on their cards, which are ported):
        - [x] The dialog and its list; overview (name, icon, join log), invites with the guild's own link, bans, deleting the guild.
        - [x] Roles.
        - [ ] Emoji and soundboard.
        - [ ] Levels with their leaderboard, and media servers (the page "Watch Together").
        - [ ] The audit log.
      - [ ] Importing history, invites' page, NSFW channels.
- [ ] E4 Guilds: events, lists, documents (phase 11).
- [ ] E5 Settings, admin and developer pages (phase 13).
- [ ] E6 What `electron/` does: updates, notifications, tray, push to talk, overlay, game
      capture and activity, start with the computer.
      The tray is there (`app/src/shell.rs`: `Shell` is given what's unread with `set_unread`). Still to do: its
      settings (close to the tray or not, and where the window was, kept between starts), bringing the
      window forward on Wayland with the token a click gives (`Asked::Open`), its words in the four languages
      (today's are English only), and seeing whether today's app also shows in the old kind of tray (i3's bar).
      Shortcuts and push to talk are there (`Keyboard`), used by nothing yet: the app is to have one, `hold` only
      during a call with push to talk on, and to let go of the shortcuts while a new one is recorded. On Wayland the
      person may choose other keys than those asked for (the portal's `trigger_description`), so the settings should
      show those; and the portal wants the app's id to be that of its `.desktop` file (E8's installers).
- [ ] E7 Every row in `PARITY.md` done or n/a; the app around it all (phases 1 and 14).
- [ ] E8 Security review of keys, storage, links, files and updates; measurements against
      Electron; installers (with `voicaw-decoder`, FFmpeg's libraries and both licences; Linux needs libva);
      the PDF and video processes shut off from files and the network. **Then the user decides on releasing.**

## Questions for the user

- The guild's media server at home: the native app never asks a private address (192.168.… and the like) for pictures or videos of other sites, so that nobody's
  link makes it look around a home network. Our server only takes public addresses for a media server, but at the home where it stands, its name may lead to a private one,
  and then the native app shows no posters there, and wouldn't play its videos. Today's app asks it, as a browser does. Allow it for the address that a guild has connected
  (whoever manages the guild then decides what's asked there), or leave it refused? It's refused until then.
- Found in today's app: with more people in a voice channel than fit on its page, the first ones can't be reached: they're centred, so they're over
  the top of what can be scrolled (1206 px of them, with 40 people in a small window; `.voice-view-tiles`, `align-content: center`, in `voice.css`; `safe center`
  would do). The native app scrolls from the first. Fix today's?
- Found in today's app: while a channel or category is dragged and the list scrolls at its edge, it's left behind by as much as was scrolled,
  though it's meant to follow the pointer (`useChannelDrag.js`, `dy`). And the channel under it lights up as under any pointer, so its gear
  shows through the open channel, which is half transparent. The native app has neither. Fix today's?
- Found in today's app: on somebody's card, "Change" (their level) is the plain blue of a web page's links, and the lists to choose from beside
  the amount are Bootstrap's own grey, in every theme: the card is outside of what the app's own look is for (`.vc-column` and the like). The
  native app has them in the theme's colours. Fix today's?
- Found in today's app: the list of a stream's qualities is meant to have a line over "Receiving…", but it has none: `voice.css` asks for
  `--vc-border`, which no theme has. The native app has none either until then. `--vc-border-light` in both?

- Found in today's app: with "Show pictures and videos from links straight away" off, a card's small picture waits behind a
  button that's meant to be 80 px square, but is 43 px wide (`.embed .embed-thumbnail` wins over `.link-media-show` in `dms.css`).
  The native app looks the same until then. Fix both?
- Found in today's app: in the light themes (Light, Slack) the picture viewer's name, buttons and arrows are dark on black, so they can
  hardly be seen: `imageViewer.css` takes `--vc-fg` for what's always over black. The native app looks the same until then. White in both?
- Found in today's app: in Guild Settings → Bans the button "Unban" is as wide as half of the page: what's meant for the second thing in a line of
  the invites' list is meant for this one too (`.guild-settings-list li > :nth-child(2)` in `guilds.css`). In the native app it's as wide as its words. Fix today's?
- Found in today's app: in Guild Settings → Roles, "Reset" also unticks "Allow anyone to @mention this role", and "Save changes" stays on: the draft
  it makes has no `mentionable` (`RolesSettings.jsx`). Saving then takes it away. And what's said under that one stands 5 px further in than under all the others. The
  native app puts back what was saved, and has them in line. Fix today's?
- Found in today's app: in a book, a drawing (SVG) that only says its shape (`viewBox`), not how wide it is, isn't seen at all: its box is
  0 px wide (`.epub-svg-image` is an `inline-block`, `EpubReader.jsx`). Covers are often made so. The native app shows it as wide as the
  page. Fix today's?
- Found in today's app: beside a short name at the top of a chat, "Last seen just now" is cut off ("Last seen just…") though there's
  room, as it may only have half of what it and the name take. The native app does the same until then. Fix both?
- Found in today's app: on the Friends page, Enter on one of a row's buttons (Accept, Remove friend...) also opens the chat, as the
  row hears the key too (`Friends.jsx`, `onKeyDown` of `.friends-row`). The native app only does what the button says. Fix today's?

- Found in today's app: under a group in the list of conversations, "4 members" is written straight in English
  (`DmSidebar.jsx`), whatever the language. The native app has it translated. Fix it in today's too?

- Found in today's app (by reading it, not tried): whoever calls somebody and hangs up at once may leave them ringing. `hangUp` tells the
  server while `startCall` is still making the key or waiting for its answer, so the server may not know the call yet; it then rings
  for 45 seconds with nobody there, and is a missed call after. The native app hangs up again once it's been answered.

- Found in today's app: a poll's "End poll" is larger than the links beside it, with wide gaps round it, because the
  notice of a poll that ended has the same class name (`.poll-end` in `dms.css`). Is that meant? The native app looks the same
  until then.

- Found in today's app: a poll that can't be sent stays in its dialog with what went wrong, and is also kept at the end of the chat with
  "Retry". Whoever presses both "Post" and "Retry" posts it twice. Should the dialog close instead, or the poll not be kept? The native
  app does as today's until then.

- Found in today's app: `™` (and maybe other plain signs Twemoji draws in dark ink) is nearly
  invisible on the dark themes, because the emoji font draws it. Should both apps show it as
  ordinary text? The native app does as today's until then.

- **How Settings → Devices names the native app.** Today's app takes the name from what a device says it is, and only
  knows `Electron/` as "Desktop app on ...". The native app says `VoicawDesktop/1.0 (Linux)`, honestly, so it's listed as
  just "Linux" or "Windows" until one line of `client/src/utils/deviceName.js` knows it too. Is that line all right in the
  release that brings the native app? (Holds nothing up.)

- **Found in today's app:** a server that's too busy for another websocket (20 not yet logged in from one address), or
  that didn't hear the login within 15 seconds, closes it with the same code as a login that's over, so today's app logs
  the person out. The native app tries again instead. Worth fixing in today's too? (`ws-client.js` `onclose`, code 1008.)

- **Found in today's app:** a toast is 350 px wide and left of the middle, because Bootstrap has a class `toast` too; the
  stylesheet asks for 440 px in the middle. The native app does what the stylesheet asks. Fix it in today's too?

- **Found in today's app:** an emoji somebody added under the name of a standard one (`cat`, `fire`, `ok`) shows as
  `<🐱12>` in messages: `:cat:` inside its `<:cat:12>` is replaced first (`remark-emoji` before `rehypeTwemoji`). The
  native app shows their emoji. Fix it in today's too?

- **Found in today's app:** in Chrome, a click on the picture of a video that plays in the corner doesn't pause it, though it's meant to:
  what follows a drag (`useCornerDrag.js`, `setPointerCapture`) takes the click. Its button does pause it. The native app pauses it on a
  click. Fix today's too?

- Found in today's app, and the native one does the same: ten seconds after somebody left a group's call the server takes them out if they
  aren't back (`REJOIN_GRACE_MS`, `server/calls.js`). If they come in again in just that moment (the tenth of a second or two between being let in and
  being in the room), from another device or a restarted app, it takes them out as well while the call goes on: they stay at "Connecting…" without being in it, until they hang up. Should the server look
  again before it takes them out, or the apps say that they're out?

- Found in today's app: once somebody is brought to an old message in a channel, "You're viewing older messages" with "Jump to present" is there, but
  out of sight under the message box: the list of messages is as high as all of the page (`.message-scroller`, `height: 100%`), so the strip is pushed below,
  and a second scrollbar comes up beside the first. The native app shows it above the message box, as it's meant. Fix today's too?

- Found in today's app: three looks of a bot's selects aren't meant. One with nothing chosen yet is half see-through, as if it couldn't be pressed (Bootstrap has
  a class `placeholder` too); its list is 18 px too far to the right (`.dm-message-content ul`); and in a list of people each picture is as wide as the list
  (`.dm-message-content img`), so hardly one fits. The native app does what `bots.css` asks. Fix today's?

- Found in the server: a bot's form that its bot didn't answer can't be sent again. It stays open with what was filled in, but the server has forgotten it by then
  (`submitModal` in `server/interactions.js`), so a second try only says that it has expired. In both apps. Should the server keep it until a bot has answered?

- Found in the server: where a bot asks for a person or a role (a "mentionable" select), a role whose number is also a member's is taken for that member
  (`checkSelect` in `server/interactions.js` looks for a member first), whichever app it's chosen in. Should the apps say which of the two it is?

- Found in today's app: with messages on one line each (compact), the message a thread started from still has its picture and the whole date, and the text is
  right against the date (`ThreadStart` in `ThreadPane.jsx` makes its own row, and `dms.css` takes away the space). The native app shows it as any
  other message there. Fix today's?

- Found in today's app: the soundboard's panel goes past the end of the window the first time it's opened over the page's button, once there are other guilds' sounds: it's
  placed before they've come (`SoundboardPanel.jsx`, the effect that places it only follows the guild's own). The native app keeps it inside. Fix today's?

## Answered

- **Games on Windows** (2026-12-31): the installer may include OBS's hook and its helpers, although they're under the GPL v2:
  "yeah you can include OBS". As today's app does: the same unmodified files, with their licence and source, driven by our own code as
  separate programs. Only these: nothing else under the GPL.

- **YouTube plays inside the app** (2026-12-30): not in the person's browser. "Functionality should be the same as it is
  now." The same for Watch Together with YouTube (E2). It takes a web view, only for these: Windows has one, on Linux it has
  to be installed (WebKitGTK, LGPL, the system's own library).

- **Building the Windows call parts** (2026-12-24): GitHub may, as long as nobody's live desktop,
  mobile or web app changes. See Pushing.
- **Keeping the keys** (2026-12-24): in files locked with a key held by Windows or the Linux
  keyring. **Never ask for the password at every start** ("unacceptable"). On Linux without a
  keyring: files only the user's account can read, as today's app keeps its data, and say so in
  Settings. The native app logs in as a new device; nothing is moved from Electron.
- **FFmpeg for videos** (2026-12-24): yes, although it's LGPL. A separate library file beside the program,
  with a line in the licences, built with only the decoders we need and nothing under the GPL. Why: today's
  app has it too (Electron's), and the only H.264 decoder with a permissive licence (OpenH264) is too slow:
  4K at 14 pictures a second here (FFmpeg 28 on one core, 60 on four).

## Log

- 2026-12-24: plan written. Nothing of `native/` exists yet.
- 2026-12-24: A1. Workspace, empty window, `check.sh` (format, clippy, tests, licences and known
  vulnerabilities, no GPUI in `voicaw-client`), `bench.py`. All checks pass; `client/core`'s
  browser half is now its own file, its 22 Rust and 40 JavaScript tests pass. Empty window: first
  frame 185 ms, 121 MB (about 56 of it software drawing), 0.7% processor idle (see B7). A first
  build takes about 15 minutes with the checks, later ones seconds to a few minutes.
- 2026-12-24: A3, translations (`i18n.rs`). Same text as i18next in all four languages, for a sample of
  strings and plurals and every count to 129. The first push of `native-app` also put `10dfd980`
  (Back closes menus on phones) on GitHub, which `master` there didn't have yet.
- 2026-12-24: A3, theme colours and sizes (`theme.rs`), made from `voicaw.css` when building. All 53
  colours of the six themes and Slack's side are the ones Chrome works out.
- 2026-12-24: A2. `check-windows.sh` compiles the Windows code here in Docker; GitHub builds the real
  .exe on each push of `native/`, runs the tests, starts it and photographs it (3.5 minutes). Empty
  window there: first frame 127 ms, 15 MB. The picture showed the window bigger than a small
  screen, title bar out of reach: now it's never bigger than the screen.
- 2026-12-24: A3, fonts, icons, emoji (`native/assets/`, `ui.rs`). `examples/gallery.rs` and
  `compare/gallery.mjs` draw one page in GPUI and in Chrome: Figtree in five weights and slanted,
  icons and Twemoji match by eye; Japanese and Thai come from whichever system font each picks.
  First frame 164 ms, 121 MB. Found in today's app: ™ is nearly invisible on dark themes, as
  Twemoji draws it dark; the native app matches it for now. The window still opened with its title
  bar half off a small Windows screen (GPUI's bounds are the inside); it leaves room now, to be
  seen in GitHub's next picture.
- 2026-12-24: A4, `native/compare/`. `drive.mjs` starts the app on a screen of its own, clicks, types and
  scrolls with real input events, finds parts by the name given in Rust (`.named("...")`, only
  with `--features drive`) and photographs it; `today.mjs` runs today's app from `e2e/` beside it
  on ports 5287/3287; `sideBySide` puts both and what differs in one picture. `driven.mjs` checks
  the driver, `window.mjs` is the comparison to copy for a new screen. Always look at the
  pictures: the percentage alone hid a black one. Typing what no key types (emoji, Thai) comes
  with B1.
- 2026-12-24: A5, `native/vectors/`. `crypto.mjs` has today's code make every format in the three
  docs (backups, recovery, login, DMs, notes, reactions, calls, group log, keys, messages, names
  and pictures, previews, attachments, post-quantum) and records what it answers: 281 cases, many of
  them damaged, moved or with a wrong key. `read.mjs` runs today's code on such a file, so what Rust
  makes in C1 is checked by it too. What only stays on one device (the offline copy, the search
  index) isn't there: the native app keeps its own. GitHub's picture of A3: the whole window with
  its title bar is on the screen; first frame 142 ms, 17 MB.
- 2026-12-24: review of A. Reread all of it: one way to find a string and one to read a stylesheet
  block instead of two each; GitHub's Windows build also runs when the shared text or colours
  change; a check of text keys, claimed in a comment but not there, is now part of D1. Nothing
  unused, no crate to drop. Every check passes; speed and memory as after A3.
- 2026-12-24: B1, the message box without its window (`native/client/src/editor`). Same as today's app on
  every sample of `vectors/editor.mjs`: 26 messages with objects read and written, every place in 13
  texts for deleting words, 3,000 texts (most random) for the markdown preview. Differs on purpose:
  a letter outside the basic plane (𝐀) counts as one letter, today's app splits it.
- 2026-12-24: B1, text on screen (`native/client/src/segment`, `native/app/src/{rich_text,message_box}.rs`).
  Lines and words are cut where Chrome cuts them on all 20 samples of `vectors/breaks.mjs` (Thai,
  Japanese, Chinese, Korean, Russian, addresses, emoji): ICU's rules, its dictionaries read by the
  cheapest way through (ICU4X's own way splits common Thai words), Chrome's own rules for ASCII. The
  dictionaries add about 3 MB to the program once it uses them. `compare/texts.mjs`: beside today's box in all six
  themes, the same by eye; lines are up to 1 px higher (GPUI rounds heights up), and Thai and Japanese
  letters come from another system font. Differs on purpose: a comma after a mention never starts a
  row. 4,240 characters: 0.85 ms to lay out, nothing on the frames after.
- 2026-12-24: B1, the box itself (`native/app/src/message_box/`, `rich_text.rs`). `compare/box.mjs` does the
  same keys and mouse in today's box and this one (295 cases: arrows, words, lines, Home and End, selecting,
  deleting, clipboard, undo, clicks, dragging, scrolling) and compares where the cursor ends up. `compare/
  ime.mjs`: a Thai keyboard, dead keys, and Japanese through fcitx5 (in a container), composed in the box and
  in fcitx5's own window, which opens at the cursor. Not tried: ibus, Wayland, and Windows' own input
  methods and keys (Ctrl+Right also goes over spaces there): for D5, on the user's PC. Differs on purpose:
  Shift+Right on a selected mention makes the selection longer, today's app loses it. Found by it: the
  box's text is 16 px, not the 15 px of messages; a click quicker than a frame went on selecting.
  GPUI lost the input method for good in about one start in four (window focused before the input method
  had answered; open upstream): fixed in our own copy of that one crate, `native/patched/` (its README says
  what and why); 15 starts of 15 keep it.
- 2026-12-24: B1, spellcheck (`native/client/src/spelling.rs`, `native/app/src/spelling.rs`), with `spellbook`
  (Hunspell in Rust, MPL) and today's two dictionaries, copied to `native/assets/dictionaries` and checked to be
  today's by `vectors/spelling.mjs`. The same words looked at in 1,500 texts, the same 12,000 words right or
  wrong as nspell says; `compare/spelling.mjs`: the same underlined after the same typing, 27 of 27, and the wave as
  Chrome draws it. Reading a dictionary: 8 ms, not on the window's thread (140 for nspell); a word: 0.7 µs.
- 2026-12-24: B1 measured, now in `bench.py`: 13 ms from a key press to seeing it, 17 at the end of a line of
  3,900 letters, on this server without a graphics card. That line first cost the window's thread 13.4 ms a key,
  nearly all shaping it again: lines are now shaped in stretches kept over edits, 7.0 ms. B1 done.
- 2026-12-24: B2, most of it (`native/sound`). DeepFilterNet's sound is today's; RNNoise's (`nnnoiseless`)
  differs by 55-80 dB below it, after halving what goes in: it hears twice as loud as RNNoise. `sonora`
  (WebRTC's echo canceller in Rust) was within about 1 dB of WebRTC itself in six rooms, at half the time.
  Device streams go to PulseAudio/PipeWire directly, not through cpal, which can't name the app. Found on
  the way: PulseAudio records the speakers when the last microphone's unplugged (now "lost"), and PipeWire
  holds a microphone back when it shares a connection with playback (now its own). 43 ms (94 with PipeWire's longest cycle) from playing to
  hearing. Never tried on a real microphone.
- 2026-12-24: B2 done. Without a sound server, cpal's playing thread can go round for ever once ALSA stops
  taking sound, and closing waited for it: now the sound's cut off at once and closing waits half a second
  at most. Speakers that stop (`fill` dropped) are to be opened again, like a lost microphone. ALSA was only
  tried through its PulseAudio plugin, with the server killed in the middle, not on a sound card.
- 2026-12-24: B3, first part: `attachment`, checked against the 15 cases of `vectors/crypto.mjs` for whole
  files and ranges (damaged, cut short, said to be bigger: refused). Reads 617 MB/s. LiveKit's library
  already has decoders for VP8, VP9, AV1 and Opus in it. The rest waits for the FFmpeg question.
- 2026-12-24: B4, first part: `native/pdf`. `hayro` (Rust) against PDFium (C++, only run in a sandbox by Chrome)
  on Mozilla's 1,133 test PDFs, Poppler deciding: each wrong on its own about 20 times, the same speed, and
  hayro never crashed or hung. So hayro, no library file to bring along. Drawn in a second process, as nothing
  else can stop a PDF that never finishes: it's ended after 20 seconds or 2 GB. Most open in 2 ms (with the
  process starting) and draw page 1 in 12 ms, 95 in 100 within 102 ms. `compare/pdf.py` does this again.
  Known: forms' missing appearances and shapes without one aren't drawn, layers hidden by an expression show.
- 2026-12-24: B4, second part: a page's text, links and contents, checked against PDF.js on the same 1,133 PDFs
  (`compare/pdfText.mjs`, a minute): 1,032 of 1,108 the same letters, the links of all 45 that have some, the
  contents of 148 of 153 (the other five differ only in a `/` or a control character). The files
  that differ most have no letters given for their glyphs: we use the font's own table, then the glyph's
  number, where PDF.js mostly gives nonsense. Better than today's: words with Arabic vowel marks, text on hidden
  layers or cut off the page isn't there. Known: Chinese PDFs whose old fonts have two glyphs to a letter
  (`XiaoBiaoSong`, `SimFang-variant`) give nonsense, which PDF.js gets right. Find ignores accents, capitals
  and hyphens at a line's end, as today's does.
- 2026-12-24: B4 finished: `app/src/pdf`. Our own layout in the screen's whole pixels (GPUI's scrolling is too
  coarse far down a long PDF), pages drawn in parts of up to 2048x1024 by a thread that always takes the
  nearest to the screen, half a screen ahead; zooming stretches the old picture until the new one's there.
  A page that never finishes doesn't hold up the others: once nobody waits for it, its process is ended and
  another started. Checked by `compare/pdf.mjs` (real wheel and keys) and the layout's tests, and looked at;
  not beside today's reader yet (E1, when it has its bar), sizes and gaps are PDF.js's. A 300-page PDF:
  first page after 244 ms, the program's start included, a page far away after 52 ms, 46 MB more memory
  and 20 MB for the drawing process. The program is 10 MB bigger, all `hayro`'s code; starting isn't slower
  (169 ms with it, 168 without, 20 times each). Smoothness on a real graphics card: at D5, by the user.
- 2026-12-24: B3, second part: `native/video` and `native/decoder`. FFmpeg 8.1.4 and dav1d 1.5.5 from their own
  source, 10 MB, only what today's app plays. In a process of its own, which has neither keys nor files: it asks the
  app for the bytes it needs, so only what's played is downloaded. Checked with small files that say in
  each picture which one it is (`decoder/tests`): H.264, HEVC, VP8, VP9, AV1, five kinds of sound, turned by a
  phone, pixels that aren't square, HDR, exact seeking, damaged files, failed downloads, with and without the
  graphics card, and losing it halfway (tried once by hand). Ours goes to the exact picture where FFmpeg's own
  tool can land after it. On this server (4 small cores, a small Intel graphics chip), shown 1,280 wide:

  | | first picture | pictures a second | processor time |
  |---|---|---|---|
  | 1080p60, 6 s, without the card | 67 ms | 146 | 8.5 s |
  | with it | 36 ms | 157 | 2.1 s |
  | 4K30, 4 s, without the card | 442 ms | 44 | 13.8 s |
  | with it | 71 ms | 78 | 1.0 s |

  (Processor time includes going to 3 s once more.) What made the difference: the card also makes the picture
  smaller before it's copied out, MP4 and WebM are opened without decoding the first picture twice, and HDR has its own
  small conversion (4 ms to start, FFmpeg's took 4.5 s). 4K at full size only reaches 22-28 a second here: copying it
  from the card, and to the app. Direct3D has never been tried: GitHub's Windows has no graphics card.
- 2026-12-24: B3, last part: videos and sounds play in the window. The sound's clock decides which picture shows,
  with the delay the speakers say they have, so Bluetooth's is counted too; without speakers it goes by the time.
  Sound is decoded half a second ahead and three pictures, a late picture is left out rather than held up for, and
  the window's only drawn when there's a new one. A size that changes is decoded again at the new size, paused too.
  GPUI slows a window that isn't used to 30 a second: turned off, or a video beside your work would stutter.
  Checked by `decoder/tests/player.rs` (speakers that go, slow and failed downloads), `compare/video.mjs`
  (a file encrypted by today's app, real keys, looked at) and `compare/video.py` (what the speakers play
  recorded against what's shown, 50 pictures a second): the picture 29-35 ms after its sound on PulseAudio, at
  most 24 on PipeWire, at least 595 of 600 pictures shown. 1080p60 across the whole window is 40 a second here, as
  the server draws without a graphics card (that's 1.3 of the window's 1.5 processors; ours is a quarter of one). With
  it open, 150 MB and 40-65 MB for the decoder. Not tried: real speakers, Bluetooth, and Windows' sound (B6).
- 2026-12-24: B5, first part: `native/desktop`, notifications. GPUI has its own, but without a picture, and on Linux
  they can't be taken down when the chat is read elsewhere. Ours are one D-Bus conversation on a thread of its own (Linux) and
  toasts (Windows); nothing's connected to before the first. Checked with a stand-in desktop on a private D-Bus
  (`desktop/tests`) and on a real one, Xfce in a container (`compare/desktop.py`, looked at): it showed that Xfce makes
  a button of the click, which needs a word in the person's language (`open_label`, for D and E to give). On Windows
  the test asks Windows' notification centre what's there; how a toast looks there hasn't been seen.
- 2026-12-24: B5, second part: the tray. Closing the window really closes it and only the page's state stays, so in
  the tray the app is 17 MB when it started there; after a window was open it's about 100 MB here, of which most is
  the software graphics driver a real graphics card doesn't need. Opening it again takes 179 ms, as long as starting.
  GPUI's Linux part was changed for this (`patched/README.md`): it lets go of the graphics driver with the last
  window, and a window comes back where it was. One app at a time is a lock on the app's folder, and a socket (Linux) or
  event (Windows) through which the second asks the first to come forward. Checked on real Xfce
  (`compare/desktop.py`, looked at): the dot, a click, the menu, minimised, closed and opened four times without
  moving, started hidden, started twice. On Windows: GitHub does the same (`windows/try.ps1`). Starting is as fast as
  before (166 and 168 ms, 20 times each, by turns); the program is 3 MB bigger, mostly D-Bus.
- 2026-12-24: B5 finished: keys while another app is used. A thread that waits for the system and is never woken
  otherwise (`global-hotkey`, the usual library, asks X11 20 times a second). X11: its own key grabs, and XInput's raw
  events for the held key. Windows: `RegisterHotKey`, and Raw Input for the held key, not a hook as today, which every
  key of every app has to wait for. Wayland: shortcuts from the GlobalShortcuts portal; the held key only in our window
  and X11 apps, as today, since the portal would keep it from everything else during a call. Checked: the list of keys
  against today's and Linux's; on real Xfce with real presses (`compare/desktop.py`: Caps Lock, another app's keys, a
  Russian layout, mouse buttons); the portal with a stand-in (`desktop/tests/shortcuts.rs`), not a real Wayland
  desktop; Windows by a test on GitHub that presses keys. `bench.py` not run: the app doesn't use this yet. For the
  review of B: D-Bus's `blocking` thread wakes twice a second (0.1 ms of processor time each second).
- 2026-12-24: B6, first part: Windows' sound through our own `wasapi.rs` instead of cpal, which doesn't convert a
  microphone's sound and can't listen to one program. Follows the default device by
  itself. No helper program any more for a share's sound (`stream-sound.cpp` today). Under Wine, in the same pretend room
  as Linux (`compare/sound.py wine`): no gaps, echo cancelled by 38 dB, 86 ms from playing to hearing (30 the room's).
  On GitHub: a pretend sound card (Scream) is installed first. No real microphone tried.
- 2026-12-24: B6, second part: `native/screen`. Windows.Graphics.Capture, then the graphics card makes the picture
  smaller and into the colours a call sends, so that a 4K screen shared as 1080p costs 3 MB a picture to fetch, not
  33 (WebRTC's own capturer fetches it whole and does the rest on the processor). A picture that doesn't change
  comes once a second. On Windows 10 a shared screen has Windows' yellow line round it, which only the sharer sees.
- 2026-12-24: B6, third part: `native/call`, LiveKit's library (0.15) in one program with GPUI
  (`app/tests/one_program.rs`). It needs Clang 21 on Linux, which `call/clang/fetch.sh` puts in `target/`; on Windows the whole
  program has the C library inside it (`.cargo/config.toml`). The library **trusted the server about encryption**: one
  that answers "your voice isn't encrypted" got it unencrypted, and one that says so of others could play its own
  sound to everyone. Tried with a server that lies (`call/tests/call.rs`): it heard the whole voice, and with our changed copy
  (`patched/README.md`) only noise. Today's app isn't affected: LiveKit's JavaScript library doesn't ask the server
  about what's sent, and `voiceClient.js` refuses what comes unencrypted. It also attached the decryption some time
  after the first packets could come. They were decoded while still encrypted: a burst of noise, and then the voice up to
  8 dB too loud for a moment, as the decoder goes by what came before (3 of 132 joins of a voice that just began).
  Ours is attached before anything can come: none of 326.
  On GitHub the screen part ran for the first time: pictures and sizes were right, but it wasn't told that a window
  was closed (Windows' event needs a thread with windows' messages), so it now looks for itself, only when no
  picture comes.
  Then all of it passed there, on Windows Server 2022: two in an encrypted call, the server that lies, sharing until the
  window is closed. A picture takes 10 ms (12.5 at the slowest 1%) at 1024 by 768 on that machine, which has no graphics
  card: the processor does the card's work. Not tried: a real graphics card, a 4K screen, and what a share costs a
  game that's being played (the user's PC, after D5).
- 2026-12-24: B7, right-to-left text. It was one endless line cut into rows, so the first row had the end of the
  message, and mixed looks were drawn over each other. Now a line with such text is shaped word by word, broken into rows in
  reading order, and each row is put in order by Unicode's rules (`unicode-bidi`), as in Chrome: the cursor, clicks,
  selections, backgrounds and lines go through the same `Run`s. Everything else is shaped as before. Compared with
  Chrome: `compare/texts.mjs` (looked at, six themes) and 41 cases of keys and mouse in `compare/box.mjs` (336 of 336 the same).
  Left and Right go in reading order, as today's do. Signs that force a direction (U+202D, U+202E) don't turn
  letters round, unlike today, so a file can't be made to look like another kind by them. Lines start at the left
  whatever language they're in, as today.
- 2026-12-24: B7, screen readers. The box is a text field with a row for each of its rows; the cursor, the selection
  and where every letter is are told of, a mention is one character that reads as its name, and what's asked (move the
  cursor, select, write) is done. Nothing of it is worked out while no screen reader is there. Checked over the
  accessibility bus as Orca does (`compare/spoken.mjs`), not with Orca speaking. Rows with right-to-left text don't tell
  where each letter is, only the text and the cursor.
- 2026-12-24: B7, the overlay's windows. Checked on Xfce (X11) and Sway (Wayland, the first time the app ran on it)
  over a window that fills the screen. A window is only shown once clicks go through it, and the keyboard goes back to
  the game before the unlocked one is closed: otherwise a click came to us now and then, and Xfce left nobody with the
  keyboard. On Wayland it needs layer-shell, which GNOME hasn't: no overlay there. For E6: on X11 GPUI's display is
  all the screens together, so the game's own screen has to be looked up. Found on the way: on X11 a window that was
  maximised or full-screen didn't open so again (fixed in the patched copy, checked by `compare/desktop.py`).
- 2026-12-24: B7, X11's input methods and idling. The input method is watched by its selection, so one that starts
  after the app or again is connected to (`compare/ime.mjs` starts it late, stops it while composing, starts it
  again). GPUI's timer ran at the screen's rate for as long as a window showed; now only while a frame's wanted, and
  the first after a pause comes at once. The polling also hid that a graphics driver's threads can take our events
  from the shared connection: it has its own now. `bench.py`: 0.0% idle.
- 2026-12-24: review of B. Reread it all. `rich_text.rs` had grown to 1,100 lines doing three things: it's now
  `rich_text/` (the paragraph, `shape`, `rows`, `drawing`), nothing else changed. A format written twice and a needless
  `Rc` gone; no crate unused, no switched-off test. Idle, one thread of 40 still wakes: D-Bus's (`blocking`), twice a
  second for 0.1 ms, which only our own copy of that crate could change: not worth one. Pictures of a PDF that aren't
  shown any more leave the graphics card by GPUI's own limit (64 MB). Every check again: `check.sh`, Windows build,
  `box.mjs`, `spoken.mjs`, `driven.mjs`, `texts.mjs`, `video.mjs`, `desktop.py`. Only GitHub's Windows run of the
  message box's screen reader check and of the overlay is still to come.
- 2026-12-24: C1: `client/src/encryption/` (keys, backups, recovery code, safety number,
  OPAQUE on `opaque-ke` 3, as 4 can't read what the server keeps; DMs, notes, groups, previews, post-quantum) and in
  `attachment/` the addresses, sealing and files in one piece. All cases of `crypto.json` get today's answers, and 45
  things made by Rust open in today's app (`target/vectors/made.json`, now in `check.sh`). JSON is read by the core's
  `JSON.parse`, base64 as `atob` does, spaces as JavaScript has them: 300,000 random texts gave the same links, names
  and addresses, but for invalid `xn--` hosts. Release: a DM opens in 1.4 µs, a signed group message in 0.23 ms.
  Two known vulnerabilities come with `opaque-ke` 3's own crates and can't reach us: one is only in nightly builds, the
  other in arithmetic our curve doesn't use. `deny.toml` says why, and refuses them anywhere else; for E8 again.
- 2026-12-24: GitHub's Windows run 51603155852 (`a4d53b53`): build and tests pass, but both `windows/spoken.ps1` and
  `windows/overlay.ps1` failed,
  by mistakes in the checks: the overlay's counted another text (the game had got its clicks), the other used `FindText`,
  which AccessKit hasn't; it goes by words now, as Narrator does. Writing into the box works on Windows.
- 2026-12-24: C2 and C3: `client/src/server/` (which server, requests on one network thread with `reqwest`, renewed
  logins, failures in today's words), `client/src/account/` (login, two-factor, sign-up, recovery, new password and code,
  deletion, logging out) and `client/src/device/` (the login and the keys in one encrypted file, whose key Windows or the
  Linux keyring holds, else a file only the person can read). Tested against a throwaway server with today's app as the
  other device, and with GNOME's keyring on a bus of its own; KDE's and KeePassXC's weren't tried. A keyring that's never
  answered holds nobody up for more than 10 s, once. One that's locked later isn't taken for lost: for D2, the login page
  says so and offers trying again, or logging in afresh (`Device::start_again`); whoever starts the app keeps every
  renewed login (`Server::logins`). Making a connection takes 3 ms, for the system's certificates: not on the window's
  thread, nor before the first picture.
- 2026-12-24: C4: `client/src/server/{live,reach}.rs`. The websocket is opened as the requests are (same certificates and
  proxy), tried again every 3 s, and given up after 45 s without a word (the server says something every 30) or 5 s after
  asking, which it also does by itself once the computer has slept: today's app only asks when its window comes back.
  Tested with the throwaway server stopped and started, a login ended elsewhere and a server that only looks alive;
  encrypted, by hand, with an untrusted certificate refused. Events go to the app as they come; what's playing
  (`activity`) is sent from E6, which has it.
- 2026-12-24: GitHub's Windows run 51684313189 (`abb9f9e6`): all but one part passes, the overlay's check too. The
  screen reader's got through writing and words, then .NET's old client crashed itself reading the selection. It's in
  Rust now (`app/examples/spoken.rs`), over the interface Narrator and NVDA use.
- 2026-12-24: C5, chats without their window (`native/client/src/chat/`): other people's keys (the first there is of
  somebody is kept, another isn't used until it's accepted), DMs, notes and groups, read, written, edited, reacted to,
  pinned and heard live, and the list of messages (`Timeline`). What's remembered of people and groups is sealed in
  files. Tested against a throwaway server with today's app as the other people, both ways, and against a server that
  lies: other keys, a group's older or changed list, moved, repeated and forged messages. Differs from today's on
  purpose: a group's name from somebody who's left never replaces one of the same version that was here; its members
  and keys aren't kept on the disk, but asked for again at each start.
- 2026-12-25: GitHub's Windows run 51688542713 (`16deeb10`) failed in the call test alone: its two servers started side by
  side and took each other's ports 13 times over, until one ran on ports that weren't all its own. They start one
  after the other now. The screen reader's check didn't get its turn; the next run has it.
- 2026-12-25: C6. `client/src/chat/kept/`: a copy to read without a connection and one to search, each a file of its own
  (`redb`, in Rust, MIT or Apache) that's deleted when it's turned off, sealed with the device's key. The lists of people and
  groups are kept as well. Searching 100,000 messages takes 17-22 ms (today's app: 105-144 ms, `compare/search.mjs`,
  without its database), and finds the same for each of the 45 searches of `vectors/search.mjs`. `permissions.rs` is
  compared with today's; `settings.rs` is a plain file, for the theme and Privacy so far, with October's and December's
  themes: a setting that can't be read, or a newer version's, doesn't take the others with it.
- 2026-12-25: B7 done. GitHub's Windows run 51692023498 passed: the message box is read through UI Automation, the overlay
  stays over a window that fills the screen, and the call test passes with its servers started one after the other.
- 2026-12-25: D1, the window's look and title bar. The theme, language and the window's place are read from Settings
  before the first picture, and saved without the window waiting for the disk. The bar moves the window, a double click
  maximises it, its edges and corners resize it, and it opens where it was, also after a restart: `compare/desktop.py`,
  with a compositor. Without one (X11) GPUI leaves the window manager's own title bar, so ours has no buttons then.
  Looked at in all six themes. GitHub's run 51694463797 (C6) stopped before any test, as Windows asked about the pretend
  sound card: the clock services wait now while it's installed, and it's tried three times.
- 2026-12-25: D1, menus and tooltips. `compare/pieces.mjs` uses them with a mouse and a keyboard (submenus, one that fails,
  a corner of the window, a click elsewhere) and puts them beside the same drawn by Chrome with today's stylesheets, in
  each theme: the same places and heights, only letters' edges differ. The window's text has today's line height (1.5).
- 2026-12-25: The checks. `check.sh` runs its parts side by side and the built tests three at a time: 50 seconds, with the
  same 139 tests. `check-windows.sh` compiles the tests as well now (not the app's, which need the call library): GitHub's
  run 51697449887 failed on one that only compiled on Linux. A test's server whose port was taken by another test, which
  failed one full run, tries another.
- 2026-12-25: D1, dialogs, asking before something's done, and buttons, with `compare/pieces.mjs`: used with a mouse and a
  keyboard, and beside today's stylesheets in Chrome in all six themes, within a pixel. On purpose: Tab stays in the
  dialog (today's goes on into the page behind it), and afterwards the keyboard's where it was. Different: a dialog fades
  in without growing from 97 %, and a pressed button doesn't shrink by 3 %: GPUI can't scale what it's drawn. Text is
  16 px where nothing else is said, as today's (it was 15).
- 2026-12-25: D1, errors in a pane, a list and a form, toasts, and the strip, with `compare/pieces.mjs`: a pretend server
  goes away and comes back (the strip after 2 seconds, Try now, trying again by itself), and all beside today's stylesheets
  in six themes. Details now also say what was asked, never what was asked after the `?`. Found: some errors of chats asked for a text that isn't there and would
  have shown its key. On purpose: pressing a toast leaves the keyboard where it is, and when what
  has the keyboard goes from the screen, the page has it (`frame::Page`), or the dialog that is open: keys would go nowhere otherwise.
- 2026-12-25: D1, less motion: asked of the system at the start and when the window comes forward (Linux: the portal's
  setting, or GNOME's own; Windows: "Animation effects"), so nothing waits for it. Tested on a D-Bus of its own; on Windows only compiled so far.
- 2026-12-25: D1, the layout, back and forward. `compare/pieces.mjs`: pages, the mouse's side buttons, the title, a dialog
  that goes with its page, and the list's edge dragged, double clicked and moved with the keyboard. Beside today's
  stylesheets in all six themes: the bird, what it wears and the marks look the same, letters are up to a pixel lower.
  On purpose: the bird turns without perspective, a page isn't in the history twice in a row, and Tab reaches everything in
  the window. GitHub's run 51753168563 failed on a test that read sources with Windows' line ends; it's fixed.
- 2026-12-25: D1, the scrollbar and the wheel, for dialogs, menus, the rail, the message box and PDFs. Chrome 158 was measured
  first, in a window of its own: a notch is 120 px on Linux and 100 on Windows (as many lines as Windows is set to), gliding for
  0.2 s, a second one going on at the speed of the first; the bar is 10 px. `compare/pieces.mjs`: the bar is pixel for pixel
  today's, and is dragged, pressed beside, and moved with its arrows and the keyboard. The comparisons had Chrome without
  its scrollbars until now (Playwright hides them); with them, `compare/box.mjs` still finds 336 of 336 the same. Not done:
  a middle click on the bar, and pressing the middle button to scroll by moving the mouse. A theme that's changed reaches
  the message box now. GitHub's run 51755933271 passed all the tests on Windows.
- 2026-12-25: D1 measured: first picture 166 → about 190 ms, 121 → 136 MB. Looked into: the window was empty before. Opening it
  still takes 130 ms of that (the software renderer here), our own code under 10; the first text and icons take 20, and drawing
  anything at all the memory (one coloured box costs it too). Loading the fonts on another thread meanwhile was tried:
  the whole took as long (194 against 189 ms, 20 starts each), so it's not in. To be measured on a real graphics card (D5).
- 2026-12-25: D2, what forms are made of. `compare/pieces.mjs forms` types, tabs, submits, copies, resizes and ticks; the pictures are
  within a pixel of today's in all six themes. `compare/box.mjs` still 336 of 336. Not tried: a screen reader on a password.
- 2026-12-25: D2, who's logged in and the pages before the app: `client/src/member.rs` (what's kept, written in the order it
  happened), `app/src/session.rs`, `app/src/front/`. There's no page for a server that doesn't answer: whoever was logged in
  is again at once, as they were kept, and the strip says it. Texts only this app has are in `client/strings/`.
  `compare/front.mjs` uses the real program against today's server (32 things: every way to sign up and in, suspended,
  logged out elsewhere, the server gone, a locked keyring), with the pages beside today's in all six themes; build it with
  `--features drive` first, `check.sh` leaves one without. Differs from today's: a missing field is named in words (a browser's
  bubble there), the name has the keyboard at once. Titles are 3 % wider: the toolkit has no letter spacing.
  Not tried: saving the code as a file (the system's own dialog), a login page kept while its window's closed to the tray.
- 2026-12-25: D2 done: `app/src/notices.rs`, no recovery code yet and wrong two-factor codes, used in `compare/front.mjs`.- 2026-12-25: D3, what a message's text is: `voicaw-client`'s `formatted`, on the `markdown` crate (MIT, by the author of
  today's parser). 3,000 texts, most put together at random, read as by today's own code (`vectors/formatted.mjs`), but ten
  nonsense ones, listed in the test. The parser sees each emoji as a character of no kind, as JavaScript does, or
  `**すごい🎉**です` wouldn't be bold. Nesting over 40 deep, or a mistake in the parser, shows the message as it was typed.
- 2026-12-25: D3, drawing it: `app/src/message_text`, on `rich_text`, with who's who from `known::Known` (the message box
  too). `compare/formatted.mjs` puts it beside today's own component in all six themes, and presses what can be pressed.
  A heading's bold words are extra bold, not black (Figtree has it, we don't ship it). What's attached is a pill until its step.
- 2026-12-25: D3, dates and times: `client/src/dates.rs` writes every one, from `assets/dates.txt`: what Chrome's own
  tables (Intl) say for 246 languages, made by `assets/dates.mjs` (20 s; again when there's a newer Node). ICU4X was
  tried: its short dates aren't Chrome's, and it's far larger. `vectors/dates.mjs`: 70 languages, each order and clock,
  are the same. What's automatic follows the computer's language with its country (today's app only knows Chrome's own
  list, so an Austrian computer said Januar there, and Jänner here). "In 7 hours" sleeps until it reads differently.
  Choosing them in Settings comes with Settings (E); an error's Details are written so too.
- 2026-12-25: D3, code blocks: `client/src/highlight` is highlight.js's matching in Rust, and `assets/highlight.txt` its
  own grammars for today's 37 languages as it compiles them (`assets/highlight.mjs`; BSD, its licence is beside it and
  goes with the others in E8). `regress` (MIT) reads JavaScript's regular expressions as JavaScript does. The same as
  today's in 1,490 made-up pieces (kept) and 1,442 real files (`vectors/highlight.mjs <file> <files>`, then
  `VOICAW_HIGHLIGHT=<file> cargo test -p voicaw-client highlight`). Worked out beside everything else: a message shows
  at once, its colours a moment later. Bars go sideways too (`scroll::sideways`). Highlight.js sometimes adds an empty
  line at the end, which we don't.
- 2026-12-25: GitHub's Windows tests found that Git there ends lines its own way, and `dates.txt` then read as empty:
  `native/.gitattributes` keeps every text file here as it is.
- 2026-12-25: D3, selecting: `app/src/selecting.rs`, one selection for the window as in a browser. Lines say where they are
  as they're drawn (`RichText::selectable`); what's copied is asked of `Said`, so messages that aren't drawn count too.
  `compare/selecting.mjs`: 18 of 18 copied as Chrome copies them from today's messages. A press that selected something
  presses nothing. For the list: it implements `Said` (with names and times), and scrolls while the mouse is held past
  its edge (`is_selecting`). Unlike today: three clicks don't take the line's end along, a link that's dragged selects
  its text, and selected emoji aren't tinted.
- 2026-12-25: D3, Tab and screen readers: `message_text/stops.rs` lays what Tab comes to over the text (`RichText::over`); one
  that goes on over several rows or pieces is one stop. Lines, headings, lists, quotes and code are told to a screen reader,
  a hidden spoiler only as one (`compare/spoken.mjs`, over the real accessibility bus). `Place::own_page` and `own_channel` know
  the app's own links; `Pressed(Target::Page)` is for the list to open, `Target::Link` for the browser (Ctrl, Shift or the
  middle button always). A ring goes round each row's part only on the line a spoiler starts on. For the list: `Known` has to
  say which channel a link's to, only if they can see it.
- 2026-12-25: D3, rows: `client/src/chat/rows.rs`, checked with `messageGroups.test.js`'s cases. `steps` says which rows of
  the list on screen to swap or measure again, so the rest stays where it is. Webhooks', imported and bots' messages (guilds)
  aren't in `Message` yet: their rules for going on come with them. `Settings::messages` is the display (cozy or compact).
- 2026-12-29: D3, how a row looks: `app/src/messages` (`MessageRow`, day lines with Christmas's lights and Halloween's drips) and
  `avatar.rs` (a letter, or a picture `Known` gives). The name, time and marks are the first line of the text itself
  (`message_text/head.rs`, `Around`), so they're selected, copied and spoken with it. `compare/messages.mjs` puts them beside
  today's own `MessageList` in all six themes, both displays, and compares what's copied: the same, but with the spaces
  that are seen between a name, a time and the text, which today's leaves out. For later: the tint while it's being
  replied to and one that couldn't be sent (D4), roles' colours, webhooks and bots (E3), a deleted account's plain picture,
  and mentions in a forward, which don't count (with forwards).
- 2026-12-29: `zbus` and `curve25519-dalek` updated for RUSTSEC-2026-0724 and -0620; `deny.toml` excuses one notice now, not two.
- 2026-12-29: D3, the list: `app/src/column.rs` (tested by itself) and `messages/list.rs`. `ui::under_pointer` is for anything
  lit under the pointer where things scroll: GPUI never tells a row that was scrolled under it that the pointer left. With
  5,000 messages (`compare/scrolling.mjs`, optimised, Xvfb's software drawing not counted): a frame on the way up through
  them, pages coming above, is made within 3.6 ms half the time and 9.6 at the longest; while the window's resized 5.5
  and 8.8; at rest there are none. For later: Tab goes only through links on rows that are drawn, and PageUp from the
  message box should scroll it (D4).
- 2026-12-29: D3, what's in the list: `messages::OpenChat`, given a `Chat` and `told` everything the server tells. One row of jobs
  (the newest page, then each event), so nothing's lost or out of order while it loads; what's kept shows at once and is replaced
  by the server's page. `Chat::page` doesn't fall back to what's kept any more. `chat::steps` matches rows by message: with
  the first and the last one changed at once, the whole list used to be swapped and the place lost. `compare/chat.mjs` uses it with
  today's app at the other end: live, out of reach, back, slow, never kept. In PARITY.md these are partial until a
  page shows a chat (D5), which also marks it as read and tells `Presence` which chat is open.
- 2026-12-29: D3, what's new and answers: `messages/new_line.rs` says where the line goes (tested by itself), `OpenChat` marks what
  it shows as read and brings somebody to a message (`find`: older pages until it's there, 20 seconds at most), and
  `messages/snippet.rs` is what's answered, its text `chat::brief`'s, checked against today's functions
  (`vectors/brief.mjs`), as are polls (`chat::poll`). `brief` is for notifications too. An emoji that the 300th letter would cut
  in half is left out, where today's shows "�". Compared in all six themes: Christmas's gift tag and Halloween's drips are on
  the line as well. Whether somebody's looking is whether one of the app's windows is active.
- 2026-12-29: D3, what's told of between messages: `messages/notice.rs` says it, and `message_text/notice.rs` draws it as a
  message's text is, so it's selected, copied and spoken the same way, and written again when somebody's called something
  else. `Body::PollEnded` has when its poll was sent; `Body::Members` are rows of a group's log that `chat::with_changes` puts
  between the messages; `Body::Unknown` is something newer than the app, of which nothing shows. What came of a poll
  (`Poll::with_added`, `tally`), reactions together and what's said of calls are checked against today's functions with 400
  made-up polls (`vectors/polls.mjs`). Different on purpose: a pin's time and a reaction's count aren't copied. A long line
  about a group that wraps isn't centred on its second row. `Known::other` is who a direct chat is with (D5), `Target::Pins` the
  list of pins (D5).
- 2026-12-29: D3, polls and forwards. A forward is a frame round the text it has (`Made::Forward`), so it's selected and copied with
  it; what it mentions doesn't count as mentioning anybody. A poll is a message whose question is its text and whose answers
  are `messages/poll.rs` under it, in one frame (`MessageText::card`). What's chosen in it stays while it's edited or scrolled
  away. How long is left is said again just when it reads differently. Different on purpose: copying takes a poll's
  question, not its buttons and counts; the tick is an icon, not a letter of whichever font has it. Hidden results that the
  server holds back are with guilds (E3).
  Found on the way: a message that came while End was still gliding left the list short of its end, and it didn't
  follow any more. A glide to the end now goes on to wherever that is. The `chat` example didn't compile on Windows, which
  only GitHub can tell: its run for `c599c3eb` failed for that alone.
- 2026-12-29: D3, previews of links. `chat::previews` says what's under a message (its rules recorded from today's own), a card's
  words are lines of the message like any other, and `app/src/pictures` has the pictures: fetched once they're really
  drawn (measuring a row for its height isn't seeing it), 6 at a time, decoded off the window's thread at the size
  they're shown, kept as files up to 64 MB and never on the disk. One that moves is decoded a frame ahead on a thread of
  its own, which ends when nobody sees it. `voicaw_client::outside` is the only thing that asks other sites, and only public addresses
  (`safeFetch.js`'s list, recorded): checked on the address it connects to, https only, no referrer, no name of ours.
  Fetching a page to make previews of what's sent is D4 (`services/linkPreviewService.js`).
  Different on purpose: a YouTube video opens in the browser. (No longer meant to: Answered, 2026-12-30.)
  Found on the way: links were always underlined, today's in chats only under the pointer; and a list at its end
  didn't stay there when a message in it got higher by itself. `compare/pictures.mjs` checks what a picture can't show.
- 2026-12-29: D3, files in messages. `attachment::shown` says what one is, `attachment::Store` fetches: each piece is decrypted
  and checked as it comes, so a file of 500 MB is never in memory, and it's written beside its place (`.part`) and only
  gets its name once it's whole and right. Windows gets its mark of what came from the internet. `downloads.rs` keeps on
  while somebody goes elsewhere in the app. Pictures are the ones of links with another source (`pictures::Source`); what
  was opened is kept in memory, never on the disk. GPUI can't blur, so a spoiler's cover is worked out once from a small
  copy of the picture: the same to look at in all six themes, and it costs nothing while it's shown. Different on
  purpose: a file is one line when it's copied (its name). `compare/attachments.mjs` has today's code encrypt files, a store on
  this computer, and something that stands in for the desktop's Save dialog. NSFW covers come with guilds (E3).
- 2026-12-29: D3, voice messages (`voice.rs`). The player can now go faster or slower at the same pitch, with its pictures
  (`Player::set_speed`, `video/src/stretch.rs`), so E1's video controls have it too: written here, as FFmpeg's own way needs
  another of its libraries. One that another one stops lets go of its decoder and remembers where it was, so there's never
  more than one process for them. Drawn again only when a bar fills or a second passes. `video::Heard` (a global) is where
  the app's sounds go: calls (E2) must use the same `Playing`, so that a microphone doesn't hear them; the speakers chosen
  in Settings aren't used, as today. `compare/voice.mjs` plays them. Not heard by anybody yet: polaris has no speakers, so
  how twice as fast sounds is only known from its test (the pitch stays, nothing clicks). Different: a recording that
  doesn't say how long it is, in its file or its message, gets its length once it has played to its end (today's reads it
  through first; the app's own always say).
- 2026-12-29: D3, videos (`clip.rs`). `attachment::Remote` reads a file from a server in parts, encrypted or not, and
  fetches the next one ahead once it's really played, so a jump in the network isn't seen; it asks once more after a
  second, and stops at once when nobody wants it any more. `VideoView` has a decoder only while it plays: one that another one
  stops, or another site's that only shows how it begins, stays as a picture. It's not bound to a window any more, so it
  plays on when that's closed to the tray. Words with room between their letters were too wide everywhere (each letter was
  rounded up): `spaced.rs` draws them right. Different on purpose: "This video can't be played.", as there's no browser
  here. `compare/clip.mjs` plays them from a store on this computer; another site's was tried once by hand.

- 2026-12-29: D3, AVIF. `decoder/src/avif.rs` takes the file apart itself (FFmpeg's way leaves out what's see-through, how
  it's turned and what's cut off; the ready-made parsers are MPL), and dav1d in the same locked-in process decodes it:
  still, moving, in tiles, 10 bits, HDR. One that moves keeps its process while somebody sees it, and only then. What's
  expected of each sample is what Chromium shows (`compare/avif.mjs`): it cuts only from the top left corner, for one.
  Colour profiles (ICC) aren't looked at, as with the other kinds of pictures here; browsers do: for E1's viewer.
  Also `zbus` 5.19.2 and 6.10.0, for RUSTSEC-2026-0740 and -0741, out today.
- 2026-12-29: D4, sending: `OpenChat::send` shows a message at once and brings the list to it. `chat::Unsent` (in `Chats`, so it
  goes with the login) keeps what couldn't be sent, by chat, in the order it was written: a try goes on when the chat's left, and
  one whose answer was lost is forgotten once it turns up. `Target::Retry` and `Discard` are pressed in the row. What's pressed in
  a list is now told with its message. `compare/pair.mjs` is what `chat.mjs` and the new `writing.mjs` (seconds, not a minute)
  share: today's app at the other end of a line that can be cut. Partial in PARITY.md until the composer's on a page (D5).
- 2026-12-29: D4, the composer: `chat_pane.rs` (`ChatPane`: the messages, who's typing, the composer or why there's none; what D5
  puts on a page), `composer.rs` and `typing.rs`. The messages are a cached view: typing, or somebody else's moving dots, don't
  draw them again. What's typed is kept in `Chats`, so it goes with the login. The keyboard goes to the box of a chat that's
  opened unless it's in a form's field. Better than today: with the server out of reach before the chat was ever loaded, a
  message that failed isn't taken for an older one with the same text. `compare/composer.mjs` puts it beside today's in every
  theme (within a pixel), and `writing.mjs` writes with the real keys. For D5: Escape only cancels an answer while the keyboard's
  in the pane (today anywhere), and `Known::is_blocked` is to be answered. GitHub's failed call test was a one-off.
- 2026-12-29: D4, what's done with a message: `messages/tools.rs` (what's allowed, the buttons, the menu), `edit.rs`,
  `versions.rs`, all done by `ChatPane::act`. A row knows by itself whether the pointer's on it, also when it was scrolled there,
  and only that row is drawn again. While somebody types, nothing's lit under the pointer (GPUI's own way). Better than today: an
  edit or a deletion that fails says why above the message box; after editing, the keyboard goes back to that box.
  `compare/acting.mjs` does all of it with somebody in today's app and puts it beside today's. Lists are cached through
  `named::cached`: while driven only with `VOICAW_CACHED=1`. Still to come: right-clicking a picture, a link, selected text or a
  text box has a menu of its own today (`PageMenus`), and a double click on a message can answer or react (with reactions).
- 2026-12-30: D4, forwarding: `Onward` (`client/src/chat/brief.rs`) is what's sent on, `Chats::set_onward` keeps it for a chat,
  the composer shows and sends it, `forward.rs` asks where to. The pane only says `Told::Forward`: the page (D5) gives the
  places in today's order (`useChatDestinations.js`: notes, people and groups by their latest, then guilds' channels that can be
  written in) and opens the one that's picked. `Chats` has to go with a logout, as what waits is in it.
- 2026-12-30: D4, reactions: `messages/reactions.rs` (the chips and the card over one), `reacted.rs` (who, with what),
  `OpenChat::react`. All emoji are in the program (`assets/emoji.json`, made by `assets/emoji.mjs`): `emoji::search` finds what
  today's does. `emoji::Used` is how often each is used, encrypted and kept with the account, and needs `hear` (every news) and
  `save_now` (the window's closed or hidden) from the session (D5), and `Known::used`. A menu's items with a `picture` go
  beside each other over the rest. `compare/reacting.mjs` does it all with somebody in today's app. What a double click on a
  message does comes with its setting (E5): it's nothing until somebody chooses.
- 2026-12-30: D4, the emoji picker: `emoji_picker.rs`. It draws only what's seen, so all 1849 are there at once. For Tab all of
  them are one stop, and the arrows go among them (today Tab stops at every one). GPUI can't make a letter of a font greyer:
  the kinds at its side are fainter instead until the pointer's on them. While an emoji's picked for a message, its menu is open
  or it's edited, the others do nothing under the pointer, as today. Still to come: guilds' own emoji in it, and `:name:` for
  one that's gone (E3); its GIFs tab with the GIF picker; only one kind of them (`category`, E3). `compare/picking.mjs`.
- 2026-12-30: D4, suggestions while typing: `voicaw_client::suggestions` (what's offered, and what goes in), `dates/phrase.rs`
  ("@time tomorrow 8pm"), `app/src/suggestions.rs` (the list, over the composer and in a message that's edited). A page says who
  and what can be mentioned with `Known::mentionable`, only asked while a mention's typed (D5, E3). `vectors/phrases.mjs` has
  today's code read 832 phrases at six moments (around the clock's changes too) in three orders: all the same, but no years after 9999. `:name:`
  becomes its emoji only when it's typed or pasted. Better than today: Ctrl+Z gives the name back, where today's turns it into the
  emoji again. Names are put in order without case and accents, not by a language's own rules as a browser does; no library for
  that. Still to come: guilds' own emoji in both (E3). `compare/suggesting.mjs`: within a pixel or two of today's in all six themes.
- 2026-12-30: D4, uploading: `attachment/upload.rs` (`Source`, a file or what's in memory; `Outgoing::send` gives the address for the
  message). Up to 16 MB in one request, more in the server's parts, three at a time, each encrypted by itself, so about 25 MB at
  most is in memory. Better than today: a file that was changed since it was picked is refused by its size and time, one that
  hasn't moved for two minutes fails instead of waiting for ever, and an upload that nobody waits for any more is stopped and
  forgotten on the server. It has a client of its own: `reqwest`'s time without an answer runs while a file's still going. Tested
  against a stand-in that fails parts, and against a real server of today's (17 MB in parts), where today's app opens what was sent.
- 2026-12-30: D4, what's known of a file before it's sent: `app/src/attaching.rs` (`look`), `attachment/kind.rs`. `compare/attaching.mjs`
  has today's code do the same in Chrome with the same files: sizes, lengths and pages are the same, the smaller pictures look the same
  (1% off, 5% more or fewer bytes) and are made in the same cases. Two new libraries, both for what we've drawn ourselves:
  `jpeg-encoder` (`image`'s own makes them 60% larger) and `webp` (Google's libwebp, for those with holes: `image`'s only writes them
  without loss, eight times larger). A picture's profile of colours goes along, as its colours aren't turned into the usual ones here as a
  browser does; with holes that one's without loss. A video whose pixels aren't square is given in our decoder's size: the same
  proportions as Chrome's, smaller. One too large to decode here still says its size.
- 2026-12-30: D4, a book's cover: `client/src/book` reads zips in place (`flate2`) and a book's package (`roxmltree`), both libraries
  the app had already. `vectors/books.mjs` has today's code judge 32 books and 12 zips, broken and hostile ones too: all the same, and
  the covers look like Chrome's (`compare/attaching.mjs`). A first page that isn't quite XML is only searched for its pictures; the
  reader (E1) needs a real HTML parser, and the title and contents. A test of `remote.rs` failed once on a busy host: the
  stand-in for a site noted what it was asked after it had answered. It notes it first now.
- 2026-12-30: D4, attachments in a chat, without the window: `chat/files.rs`. A test sends two files to today's app on a throwaway
  server, one of which is gone the first time: the message stays with both and goes out once it's back. Unlike today, a file that was
  uploaded before another failed isn't uploaded again, and how far they are is kept by chat, not by box. The addresses our app
  wrote had a stray `&` after the `#` (`Address::written`), which every reader skips: gone.
- 2026-12-30: D4, attachments in the box (`tray.rs`, `composer_files.rs`). `compare/tray.mjs` picks files (a stand-in for the
  desktop's dialog), pastes a picture and drags one out of another program, looks at the tray, the + menu and the drop card beside
  today's in all six themes, then sends to today's app: out of reach first, again after, one taken out, one too large. A file that isn't
  sent yet is an `Address` with the file in it (`here`), so everything that shows, plays or saves one works for it. Naming a part
  (`.named`) makes it `relative`: never name what's placed `absolute`, or only the driven build puts it elsewhere. Dashes are
  shorter than Chrome's (the toolkit's). Folders are passed over with "Upload failed", which today's app only says once it's sent.
- 2026-12-30: D4, recording voice messages (`recorder.rs`, `sound/src/recording.rs`). Opus comes from `unsafe-libopus`: libopus
  itself, translated to Rust (BSD, no libraries of its own), because the C one would clash by name with the one in LiveKit's
  WebRTC. The WebM round it is ours, and says its length and where to go to, which Chrome's doesn't. `compare/recording.mjs` records from a pretend
  microphone on a sound server of its own, sends it to today's app, and Chrome plays what arrives. Not tried on a real
  microphone, nor on Windows by hand. Different: if the microphone goes away, what was said until then can still be sent, and the time
  counts what was heard, not what the clock says. The pretend microphone needs up to 2 s to begin if nobody listens to it.
- 2026-12-30: D4, the GIF picker (`gif_picker.rs`, `client/src/gifs.rs`). A page that has one gives `Known::gifs`, only if
  `Config::has_gifs`. Only the GIFs that are seen, and those just beside them, are kept drawn. `compare/gifs.mjs` doesn't ask Klipy:
  a server between answers for it. Klipy's own answers, through a real key, haven't been tried. Different: one under the
  pointer is made brighter by a thin white, as GPUI has no `brightness()`.
- 2026-12-30: D4, previews of links in what's sent (`client/src/page/`, `Chat::preview`). `open.rs` makes them after a message is sent
  or edited, if Settings → Privacy says so; the next message doesn't wait. What's asked, and how much of it's read, is as in
  `electron/pageFetch.js`. `compare/previews.mjs` answers for the site as a proxy, so the app needs no way to ask this computer. It found
  a crash that the tests hadn't: Tokio's `timeout` has to be made on the network's threads. Different: half an emoji where a title
  is cut is left out; a system's proxy, if there's one, is used, and then it's the proxy that looks up the address.
- 2026-12-30: GitHub's Windows run 52678813284 (`5b447c9c`) failed: a test in `chat/files.rs` used `server::wait_for`, which was only
  there on Linux. It's there for every test now. `check-windows.sh` finds that here in about a minute: run it before each push.
- 2026-12-30: D4, using polls (`client/src/chat/polling.rs`, `OpenChat::poll`, `messages/voters.rs`). One thing at a time is done to a
  poll; what's chosen or typed stays if it fails. A chat that's only shown from what this device kept has results and no voting.
  `compare/polling.mjs` votes, adds, removes and ends with somebody in today's app. A vote of whoever added an answer doesn't keep
  it from being removed, only a third person's does, as today; the vectors check that, as the script has two people.
- 2026-12-30: D4, making and changing polls (`app/src/poll_dialog.rs`). New for every form: `choices.rs` (`Toggle`, `Select`, which opens our
  menu), `Field::Wrapped` (one line that goes on under itself), `form::framed_on_dialog`, and `Dialog::unless` (something in it closes
  first). What the keyboard goes to in the dialog is scrolled to. The server's told when a poll closes once it's sent, after a retry too:
  `pair.mjs` has `line.asked` for what the app asked for. GPUI leaves out half pixels of a line's height: use whole ones where lines add
  up. Different: a ticked box that can't be changed is a pale accent, Chrome's is grey.
- 2026-12-30: D4, the timestamps dialog (`app/src/timestamp_dialog.rs`). New for every form: `when.rs`, a date and a time as a browser's fields
  have them (each part typed, stepped or emptied by itself; a calendar; a list of half hours), whose logic is `dates/typed.rs`, and
  `form::dot`. The events' form needs it too. `compare/timestamps.mjs` types and picks times and reads what's sent. It found that the
  arrow keys didn't scroll a long menu, nor suggestions: the toolkit's `scroll_to_item` does nothing for what `scrolls` scrolls. Use
  `scroll::show_row`. A long menu now begins at what's chosen. Different: the fields follow Settings -> Date & time, where Chrome's
  follow its own language; the list of times has half hours, Chrome's has every hour and minute; the calendar has no "Today" or "Clear".
- 2026-12-30: D4, right click in a text box (`message_box/right_click.rs`), with corrections and your own dictionary. What an account keeps
  sealed for its own devices (emoji counts, words) goes through `client/src/synced.rs` now: a third kind is an `Own` of its own. The
  corrections are another checker's (`spellbook`), put in order as today's; what was meant is offered wherever today's offers it, for
  72 common mistakes. It missed letters doubled in two places ("dissapear"): `doubled` looks for those. `compare/correcting.mjs` has a
  second today's app logged in as ann (`pair.mjs` `today`). The spelling language is the system's until Settings has its page.
- 2026-12-30: GitHub's Windows run 52686347958 (`b20d5230`) failed: the call test timed out connecting to its own LiveKit ("wait_pc_connection
  timed out"). Nothing of calls had changed and the run before passed; the cause isn't known. If it comes back, look into it.
- 2026-12-30: D4, dragging selected text (`message_box/dragging.rs`, `Editor::drag_to`), as ProseMirror does it: what's dropped stays
  selected, one step to undo. `compare/box.mjs` has it (`dragText`): 345 of 345 the same. Only within one box: a browser also lets text be
  dragged to another box or program, and near a long text's edge it scrolls; ours doesn't.
- 2026-12-30: D4, YouTube, the trial on Linux (Xvfb, no graphics card, WebKitGTK 2.54, called from a script). A child window over ours
  would cover menus and couldn't be there on Wayland, so the player is drawn out of sight and its frames are ours to draw: scrolling, being
  cut off and lying under menus come by themselves. `GtkOffscreenWindow` is a dead end: WebKit has no media player in it, not even for a
  plain file (`networkState` 3, whatever the acceleration policy). What works: a popup window at -3000, -3000 and `gtk_widget_draw` into a
  picture of ours at each "draw": 30 frames a second, half a core, 375 MB in three processes, first picture after 1.7 s. Made up
  `GdkEvent`s given to `gtk_main_do_event` press its buttons. YouTube wants a Referer: today's `https://app.voicaw.com/`
  (`electron/youtube.js`). Not tried: Wayland (it needs XWayland, `GDK_BACKEND=x11`), a real graphics card, keys, sound.
- 2026-12-30: D4, YouTube, the helper on Linux: `native/web` (`Player`, `Hearing`; the app is to call `voicaw_web::serve` for its
  `ARGUMENT`, as for PDFs). A picture is sent only once the app has asked for the next, so a slow window gets fewer, not late ones. The
  page keeps nothing (no cookies after it closes), and what's pressed that leads to another site comes back as a link. `cargo test -p
  voicaw-web` starts its own Xvfb. Not done: WebKit's sandbox (it needs `bwrap` and `xdg-dbus-proxy` installed, and WebKit ends the
  program without them), the mouse pointer's shape, Wayland tried for real.
- 2026-12-30: D4, YouTube in the message (`web_player.rs`, `message_text/preview.rs`), `node native/compare/playing.mjs` with a site of its
  own in YouTube's place (`PLAYERS`, only in the driven build). Different on purpose: today a player loads for every link at once, here the
  thumbnail stays until it's pressed and then plays, as each costs some 375 MB. Several can play, as today. Full screen it's drawn in a
  second window; whatever window has the keyboard, Escape leaves it. On Windows it still opens the browser (`News::Unavailable`).
- 2026-12-30: D4, YouTube on Windows, written without having run (only GitHub can). `webview2-com` (MIT; it brings Microsoft's own
  `WebView2LoaderStatic.lib`, BSD: E8's list of licences needs it). The mouse and keys go in through the tools for developers
  (`Input.dispatch...`), as a window that's never in front gets none. If the pictures don't come: `CapturePreview` or
  `Page.startScreencast` are slower ways, or a window that's only see-through instead of out of sight.
- 2026-12-30: D5 split up; first its data (`directory`): 9 tests, one of them on a real server with today's app as the other
  person (friends, pins, mutes, blocks, unread, all of it again without the server). Unlike today's, every new connection asks for
  all of it again (today's leaves the people and what's unread as they were), and a message from somebody who signed up since shows
  them at once. Client: 174 passed. The Windows trial of the web player is at GitHub (`903bd512`).
- 2026-12-30: D5, the list of conversations: `home.rs` (`Home`: whoever's logged in, their `Directory`, `Chats`, `Used` and words; it says
  the news on), `directs.rs` (the list), `presence.rs` (statuses on pictures), `user_panel.rs`. `node native/compare/home.mjs <folder> all`
  has it beside today's in the six themes, then a new message, a new name, a new group, a start without the server, and logging out.
  `Chats::forget` now also forgets groups' names, as today's does (it kept them; a test has it). Pictures aren't kept between starts, so
  without the server there are letters, and pictures of groups' own weren't tried on screen. `compare/computer.mjs` is the part of
  `front.mjs` that others can use. `pictures.mjs` had failed since videos play in the message: its program is now a computer
  without a web view, where they open in the browser, which nothing had tried.
- 2026-12-30: D4, YouTube on Windows: the first run there (`903bd512`) ended with "The parameter is incorrect" before any picture, without
  saying from what. Now it says which part it was. A guess at the cause: Windows takes no pictures of tool windows
  (`WS_EX_TOOLWINDOW`), so the window isn't one any more. GitHub is to try it again.
- 2026-12-30: D5, the menu of whoever's logged in (`user_menu.rs`; `known.rs` `Mine` is for what's outside of any chat).
  `node native/compare/account.mjs <folder> all`: beside today's in the six themes, then everything in it by mouse and keyboard, also
  without the server. Different on purpose: a press outside the menu saves the words being changed, then closes it; when it can't be
  saved after that, a toast says so. The emoji people added can't be picked until there are guilds (E3). Fixed on the way: an
  empty list of conversations had a scrollbar.
- 2026-12-30: D5, a direct message's page and notes (`app/src/direct/`). `node native/compare/direct.mjs <folder> all`: beside today's
  in the six themes, then used against people in today's app: writing, drafts, what's read, blocking here and elsewhere, a link to one's
  own page, sending on, a changed and an unsigned key, without the server. The server is told which chat is open and whether the window's
  in front (`Connection::set_chat`, `set_in_front`), so it knows when not to push. The chat is opened again when the keys change under
  it. How often emoji are used is saved when the window's left, and isn't waited for when the app quits. Not tried: closing the app
  while somebody's key is being accepted. Two of these scripts can run at once with other `E2E_WEB_PORT`, `E2E_API_PORT` and display;
  `home.mjs` and `front.mjs` each had a race that this showed, fixed in the scripts.
- 2026-12-30: D4, YouTube on Windows: the second run (`ae1b93a8`) failed the same, and says where: making the pictures
  (`webview2/pictures.rs`), so it wasn't the tool window, or not only. Now the page is in a composition visual, pictured with
  `GraphicsCaptureItem::CreateFromVisual`, which needs no window that can be seen, and each step of it is named when it fails.
  Compiled, not run: GitHub is to try it.
- 2026-12-30: D5, pasted links without their tracking (`client/src/links.rs`, `app/src/links.rs`). The list's regexes run in `regress`,
  which has JavaScript's. The server's list is kept in `link-rules.json` with the server it's from (today's has one per site), read when
  it's first needed. 4,000 made-up rules: 45 ms the first time, 5 ms a link after that, without optimising. `Around::clean_links` is
  gone: the message box asks the setting itself, and forms' fields never clean. Checked in `direct.mjs`.
- 2026-12-30: D5, a conversation's menu (`conversation_menu.rs`), blocking and reporting (`safety.rs`, `report_dialog.rs`,
  `client/src/reports.rs`), the rail's unread chats (`rail.rs`). `node native/compare/menu.mjs <folder> [themes]`: beside today's in
  the six themes (`--pictures`: only those), then each item against the server, and what an admin gets of a report: what a message
  says only if that's ticked. `Home::change_there` asks the server for a change and takes the answer. Fixed on the way: a menu's row
  whose submenu is open looked as if the pointer were on it. Every other count on the rail is a golden bauble at Christmas. Not
  tried: the menu of a bot's chat (bots come later in D5).
- 2026-12-30: D4, YouTube on Windows: the third run (`9ff060c5`) draws the page without a window. It then failed on something else:
  the page wasn't told where it's opened from. A guess: browsers leave out a `Referer` with https for a page with http, as the test's
  is and YouTube's isn't. The test says http now; GitHub is to try it.
- 2026-12-30: D5, the Friends page (`friends.rs`; the lists are `Directory::among`) and somebody's menu (`person_menu.rs`).
  `node native/compare/friends.mjs <folder> all`: beside today's in the six themes, then asking, answering, taking back and removing in
  the list and in the menu, by keyboard, and without the server. Fixed on the way: icons wider than high were too small in every
  menu; `icon::wide` now knows how wide each is. That script has seven people on seven pages: two such at once filled the
  chats' 8 GB, so it runs alone. Names are sorted without accents and case, not by each language's own rules.
- 2026-12-30: D4, YouTube on Windows: the fourth run (`846608e8`) has the page's address, and its pictures, video, mouse, keys and links
  all work. No picture came of the page's new size: a visual's capture seems to stay as large as it began, so now it's begun again
  for each size. GitHub is to try it.
- 2026-12-30: D4, YouTube on Windows: the fifth run (`aa6d7b6e`) didn't get to the larger picture: the test heard of no `Referer`, as in
  the third, though the fourth had it. A guess: browsers open connections that they ask nothing with, and the test's site took such a
  one for the page's. It now only counts requests for the page itself, and answers each on its own; GitHub is to say.
  The call test timed out connecting to its LiveKit again (as in `b20d5230`, but in the other of the two tests), after a minute of
  trying. Nothing of calls had changed. It isn't tried again in the test, as it may be real: it now shows what the server said.
- 2026-12-30: D5, groups (`app/src/group/`). What a direct message and a group share moved to `talk/`. `node native/compare/groups.mjs
  <folder> all`: beside today's in the six themes (`--pictures`: only those; `--does`: only what follows), then making one, renaming,
  adding, cutting and taking away its picture, removing somebody, hiding who's in it, leaving, a changed key, a report, and without the
  server, with others reading along in today's app. Fixed on the way: the list of people to tick was made once, and stayed empty if
  friends weren't known yet; it follows them now. Not tried: pinching a picture, one that can't be read, the dialogs' Cancel.
- 2026-12-30: D5, pinned messages (`app/src/talk/pins.rs`; the panel under the header, `talk/panel.rs`, is for searching too). `node
  native/compare/pins.mjs <folder> all`: beside today's in the six themes (`--pictures`: only those), then opening it by its button and by
  a notice, jumping, unpinning here and elsewhere, one that's pinned elsewhere, each way of closing it, a group's, one's notes', none, and
  without the server. The step's line is two now: searching comes next.
- 2026-12-30: D4 is done: GitHub's run of `fa8317b1` passed, with the web player's test on Windows. What nobody has seen yet is a video
  playing in the app itself on Windows.
- 2026-12-30: D5, searching a chat (`app/src/talk/search.rs`, its calendar `days.rs`; what's typed is read by `client/src/search_box.rs`,
  with today's tests). `node native/compare/search.mjs <folder> all`: beside today's in the six themes (`--pictures`: only those;
  `--does`: only what follows), then words, phrases and each filter, jumping to what wasn't loaded, the other order, more results,
  picking with the keyboard and the mouse, days, each way of closing it, a deleted message, a group, how far a slow server is, and
  without the server. Fixed on the way: when nothing had the keyboard any more, the frame gave it to the page, but what changed by
  that wasn't drawn until something else was. `in:`, `has:embed` and a result's channel are guilds' (E3).
- 2026-12-30: D5, safety numbers (`app/src/safety_number.rs`): `node native/compare/safety.mjs <folder> all`, beside today's in the six
  themes, then the same number as the other one sees in today's app, and comparing it kept and taken back over a start. And where the
  app starts (`client/src/last.rs`, `Home::settle`): `node native/compare/starting.mjs <folder>`: the latest conversation at first, then the
  last chat; the bird; a group that's gone meanwhile, while it's open and while another page is; without the server; after logging out.
  The app doesn't start on Friends any more, so the scripts for the list, the menus and Friends go there themselves. A press on the
  chat that's open already leaves the keyboard on its row, as today: scripts press the message box before they write.
- 2026-12-30: D5, bots' chats (`app/src/bot.rs`; `chat/plain.rs` reads embeds and files): `node native/compare/bots.mjs <folder> all`: beside
  today's in the six themes (`--pictures`: only those; `--does`: only what follows), then writing, editing, what the bot writes, changes
  and deletes, blocking, deleting it here, elsewhere, and while the app was closed. A file that isn't encrypted is an `Address` with
  `is_plain`, so the players and saving are the ones there were. Differs: a sound has the voice messages' player, as there's no
  browser's; a panel is a few pixels higher, as GPUI rounds each text's height up (link previews' too). Not tried: a bot's video, saving
  its file from the window, "Message" in a bot's menu (nothing shows that menu for a bot before E3).
- 2026-12-30: Why the call test failed on some of GitHub's Windows computers and not on others (run of `e0eed787`): its server was at
  127.0.0.1, and nothing that the client sent from the computer's own address got there. The server is at that address now.
- 2026-12-30: D5 is done, so it can be tried. For the user: how smooth it is on a real graphics card, a 1080p60 and a 4K video at full
  size, a YouTube video on Windows, Ctrl and the arrow keys in the message box.
- 2026-12-30: E1, pictures by themselves (`app/src/viewer`; how they lie is `client/src/zoom.rs`, with today's tests) and their menu
  (`app/src/picture_menu.rs`). `node native/compare/viewer.mjs <folder> all`: beside today's in the six themes (`--pictures`: only those;
  `--does`: only what follows), then one that moves, going from one to the other, zooming, dragging, resizing the window, each way of
  closing it, copying, saving, the link for the browser (opened in today's app), and the tray's. Large ones are kept in halves of halves,
  so they're smooth at any size: 57 ms for 24 million pixels, optimised. GPUI's Linux part copied only text, so a picture that was copied
  wasn't one for other programs: `patched/README.md`. It also shows a tooltip where the pointer rests though something was opened over
  that: `frame::is_just_covered`. Not tried: pinching, a picture that can't be read, copying on Wayland and Windows.
- 2026-12-30: The call test passes on GitHub's Windows computers with its server at the computer's own address (run of `2294f855`).
  The scripts that play videos or AVIF need `source env.sh` first: without it `voicaw-decoder` doesn't find FFmpeg, and they only
  say that they waited.
- 2026-12-30: E1, that a file is saved, with Open file, Show in folder and Delete (`app/src/saved.rs`, `desktop/src/files.rs`): `node
  native/compare/saved.mjs <folder> all`: beside today's in the six themes (`--pictures`: only those; `--does`: only what follows),
  then with a stand-in for the desktop's dialogs, file manager and bin (`compare/portal.py`): each button, a file that's gone, one that
  nothing opens, a program (only shown in its folder, as today), no bin, and how long it stays. The recovery code says so too. The
  dialogs on Linux have the app's words instead of GPUI's English ones (`patched/README.md`); Windows has its own. No library for the
  bin: `trash` calls itself unmaintained, and it's one call to the desktop's portal or the Windows shell. Not tried: any of it on Windows but the
  bin, which has a test there; a real desktop's portal.
- 2026-12-30: E1, a video's controls and full screen (`app/src/film`): `node native/compare/film.mjs <folder> all` (after `source
  env.sh`): beside today's in the six themes, at the same place (`--pictures`: only those; `--does`: only what follows), then hiding them
  and the pointer, the bar by mouse and keyboard, how loud it is and that it's kept, and full screen by its button, f, two clicks,
  Escape and going back, with a stand-in window manager (`compare/manager.py`). GPUI can't hide the pointer when asked:
  `patched/README.md`, and one call on Windows. What's loaded is drawn as Chrome does, by how far into the file it is; it's less, as only
  6 MB are kept. How loud it is counts for every video at once; in today's, those already on the page keep theirs. Not tried: that it's
  heard as loud as it says, a file with only a sound in it, full screen under a real window manager, on Wayland and on Windows.
- 2026-12-30: E1, a video that goes on in the corner or in a window of its own (`app/src/film/away.rs`, `film/window.rs`): `node
  native/compare/corner.mjs <folder> all` (after `source env.sh`): the corner and what its message says meanwhile, beside today's in the
  six themes (`--pictures`: only those; `--does`: only what follows), then leaving the chat, scrolling it away and back, a click, dragging
  it to another corner and that it's kept, its window and closing that, going to its message, another video, closing it, deleting its
  message, and not wanting any of it. One player goes from place to place, so nothing loads again. It gives way to calls' streams from
  E2, and Settings has its two choices from E5 (`pip` in `settings.json` until then). Not as today's: a drag that starts between the
  corner's controls doesn't move it. Not tried: leaving while it's paused, full screen and keys in the corner, logging out meanwhile, a deleted
  message in a group, a guild or a bot's chat, its window under a real window manager, on Wayland and on Windows. `messages.mjs`
  uses screens 98 and up, so nothing may run beside it.
- 2026-12-30: E1, the PDF reader (`app/src/pdf`: `reader.rs` the window, `bars.rs` what's round the pages, `over.rs` selecting and
  links, `finding.rs`): `node native/compare/reading.mjs <folder> all` (after `source env.sh`): open, finding, contents, its password and a
  wrong one, a damaged file and one the store lost, beside today's in the six themes (`--pictures`: only those; `--does`: only what
  follows), then pages by number and keys, zooming, finding round the end, contents, links, selecting and copying, the place it was
  left (after a restart too, and gone after logging out), saving, closing, and a password that's written nowhere. Pages are read, for
  finding and selecting, by the thread that draws them, whenever nothing has to be drawn. As in today's, the whole file is fetched
  first. Not as today's: a page that can't be drawn has a sign on it instead of staying white; when a download fails it says so in
  plain words, where today's shows its own code's English; closing the reader forgets what was typed in the password's box at once. Not tried:
  touch, a page turned on its side with something selected on it, selecting beyond the window's edge, a mail link, on Windows.
- 2026-12-30: E1, the book reader (`app/src/epub`: `reader.rs` the window, `page.rs` a chapter as it's scrolled, `laying.rs` and
  `table.rs` how large everything is, `pictures.rs`): `node native/compare/book.mjs <folder> all` (after `source env.sh`): open, contents, a
  chapter with everything in it, a damaged book and one the store lost, beside today's in the six themes (`--pictures`: only those;
  `--does`: only what follows), then links, contents, keys, larger text with what's read staying, selecting and copying, the
  place it was left (after a restart too), a picture that moves, and closing. No web view: `client/src/book` reads the HTML (`html5ever`)
  and CSS (`cssparser`) and makes text, tables and pictures of it, so nothing in a book can run or fetch anything. Only what's nearly
  seen is drawn; the rest is measured a few ms at a time, and what's read stays put meanwhile. Drawings: `resvg`, which GPUI draws its
  icons with; their own pictures come from the book only (tested with a file's path, `file:` and `data:`). What
  both readers have in common moved to `app/src/reader.rs`, and `reading.mjs` still passes. `rich_text` can now align, justify, indent,
  raise, and use other fonts; `messages`, `formatted`, `box`, `bots`, `search` and `selecting.mjs` still pass. Not laid out as Chrome does: what floats
  is in the column, no colours or backgrounds of the book's (today's has none either) nor coloured lines, no columns, no ruby
  above its letters, `vertical-align` only roughly, and text from right to left isn't justified. At most 100 000 pieces a chapter.
  Tab goes to the links that are seen, and to the buttons under the page; not to links further down. Not tried: a large real
  book, a book in Thai, Japanese or Arabic, a mail link, a book in a bot's chat, a screen reader, on Windows.
  Older checks put right, none of them because of this step: `pieces.mjs` had the bird lead somewhere without an account (`starting.mjs`
  and `home.mjs` check it in the real program), `pdf.mjs` waited for a page that could be drawn already, and `starting.mjs` for the
  strip's dot to stop.
- 2026-12-30: E1 is done: what `PARITY.md` still had open in phase 7. Nearly all of it was there, but only checked in the examples'
  windows. `node native/compare/media.mjs <folder>` (after `source env.sh`) has it in the real program, with somebody in today's app at
  the other end: a picture whose smaller one is lost, one that's lost altogether, another site's picture that waits for a click, a book, a
  PDF and a spoiler attached and sent, one taken away again, readers opened by the keyboard, and a voice message recorded, deleted, sent
  and saved. `corner.mjs` has the keys, full screen and saving in the corner too, and that a paused video isn't taken along. The
  pretend microphone is `compare/room.mjs` now. No behaviour of the app changed. Left for later, each with its step in `PARITY.md`: NSFW
  channels, removing previews, webhooks' files, invites and events (E3), the screen kept on while recording and calls'
  streams in the corner (E2). Not tried: a video from another site (only the public internet is ever asked, and the checks have none),
  and that a recording stops after 20 minutes. A picture that was opened before is empty for a moment while it's decoded.
- 2026-12-30: E2, first piece: `native/call` has what a call needs besides sound and pictures: who's there and what they send, what the
  server lets us send, muting, cameras in three sizes, who's talking, and when a lost voice channel is joined again. Nothing but
  voices comes unasked: `Call::watch` asks for a camera or a screen, at the size it's shown. `cargo test -p voicaw-call` has it
  against a LiveKit server of its own, which is also killed in the middle of a call and started again: a muted voice stays muted,
  and what was asked for comes again. LiveKit's Rust library sends a screen's smaller copy at 3 pictures a second, today's app at as
  many as the large one: ours does too. `check-windows.sh` looks at the call and at the app with it now, its tests and
  examples too, though LiveKit's library can't be built there. Not there yet: changing a voice's bitrate while it's sent (a voice
  channel's setting, E3). Two of these in one call are all that was tried: today's app at the other end comes with the next piece.
- 2026-12-30: E2, second piece: what a call is, in `client/src/calls`, for one with somebody and one in a group: ringing, being rung,
  answering, declining, hanging up, what's said when it's over, and catching up after a lost connection. Their keys are in
  `chat/calling.rs`. A group's is only taken from somebody who's in it now and if nobody who's left has it; a call is left when
  somebody leaves the group or sends without its key; an answered call never rings again, after the app's started again either
  (kept sealed on the device, 300 of them, also after logging out). Muted and deafened are in `muting.rs`, with the settings.
  `cargo test -p voicaw-client calls::` has it on a throwaway server, with the encryption of today's app at the other end: both have the
  same key, whoever calls. That's only the key: no LiveKit is there, so nobody's been heard yet between the two apps, which comes with
  the piece after next. Nothing in the app uses it yet. Not taken over: "is in another call" (the server doesn't say so any more).
- 2026-12-30: E2, third piece: the app is in the calls that `Calls` orders (`app/src/calling`): it joins, sends the microphone through
  the chain, plays the others together through the chosen speakers, and says what came of it. The microphone's only on while somebody
  can hear it, whatever changes it goes one after the other, and each 10 ms is only sent if they aren't muted just then. Push to talk
  is the end of the chain, so the microphone stays on and the first word isn't lost; its key is only listened for during a call. A
  microphone or speakers that go are opened again; no microphone means muted, and being heard again tries again. The speakers' clock isn't the
  sender's: a sample more or less now and then keeps up with it, unheard. A call, its video and a voice message
  play side by side now, and echo cancelling hears all of them (`Playing`): before, two at once would have confused it. Logging out
  and quitting hang up first. `app/tests/calling.rs` has it with a LiveKit server of its own, somebody else in the call, and a pretend
  microphone and speakers, on Windows too; the screen kept on: `desktop/tests/awake.rs`, and in the real program while a voice message is
  recorded (`recording.mjs`: X11's own screen saver). The screen also stays on in a call without a camera, which today's desktop app
  doesn't do (as this plan has it). Not tried: a call in the real program, which has nothing to press yet, so neither its key held to talk, nor that a
  missing microphone mutes, nor hanging up on logging out; a real microphone; the screen on Wayland. Not there yet: going back to a
  chosen microphone or speakers when they're plugged in again.
- 2026-12-30: E2, fourth piece: a call with somebody, to be seen and heard: the button over the chat and in the list's menu, the panel,
  the bar over the user's panel, somebody calling, how loud they are on this device, muting and deafening, the button to hold to
  talk, and the app's sounds, which go where a call's voices go. `compare/calling.mjs` has the real program call and be called by today's app in
  Chrome through a throwaway server, with a pretend microphone and speakers: each hears the other, the server has only encrypted sound,
  and muted, deafened, as quiet as can be, the key and the button to talk, declined, hung up, logged out, quit, and no microphone all do what they
  should. `compare/calls.mjs` puts all of it beside today's in the six themes: the same but for letters' edges and where Halloween's
  glow just is. Found by it: the program ended itself when the volume's menu was closed with Escape. Found before: a microphone that
  failed twice for the same reason left somebody looking as if they were heard. And why a call couldn't be joined was
  set a moment after the call was gone: now both at once. Not as today's: a press on their picture opens their
  volume until there are profile cards (E5), and the right button does as today. Closing the window leaves the call going, as today's
  desktop app does with its icon in the tray; quitting has 0.2 s to tell the server (GPUI's limit), enough here, not tried over a slow
  connection. Not tried: a real microphone and speakers, and a group's call on the card for somebody calling. On GitHub the web player's test failed once for Windows
  (its processes weren't gone after 15 s), in a commit that didn't touch it: the test tells processes apart by name too now, as Windows gives
  an id to another program soon after, and says which are left.
- 2026-12-30: E2, fifth piece: a group's call: the button over the group and in the list's menu, the panel, the way in for whoever isn't in
  it, how loud each one is, and the card when it rings. `compare/groupCalls.mjs` has the real program and two people in today's app in Chrome
  start, join, answer, decline and leave such calls, one of which began before the program did; one of the two silenced here while the other
  is heard; and the call left when somebody leaves the group. Beside today's in the six themes it's the same but for letters' edges, who's just
  talking and where Halloween's glow just is. Not tried: names too long for their place, more people than fit in a row, and keys that
  changed (the button is off then). With two of these scripts at once and much else going on, Chrome was too slow for some
  (`direct`, `menu`), and once a press on "Change picture" in `groups` did nothing, as the dialog before it was just closing;
  each passed when run again.
- 2026-12-30: E2, sixth piece: others' screens and cameras as far as they go without a window, checked with a LiveKit server of the test's own
  (`app/tests/calling.rs`): nothing comes unasked, each picture is made as large as it's shown away from the window's thread, and again from
  the same one when that changes, as a screen on which nothing moves sends no other. What was one piece is three now. Not
  tried: a screen's sound (only that it's mixed with its own volume), and whether the others are told whose screen it is: both with the next piece,
  against today's app. The Windows build of `ba4e1341` passed, with the web player's test that failed before; why it did isn't known.
- 2026-12-30: E2, seventh piece: others' screens and cameras on the page. `compare/watching.mjs` has the real program in a group's call and in one with
  somebody, with two people in today's app in Chrome, one of whom shares a drawing with a sound and a pretend camera: it's seen in its
  colours and moves, is heard as loud as it's set apart from their voice, zoomed with the wheel, buttons and slider, goes over all of the
  screen and back, comes smaller to save data, and the others are told who watches, and that nobody does any more. Beside today's in the six themes it's the same but
  for letters' edges, what moves, who's just talking, and 1 or 2 px in the list of qualities. Found by it: the panel took as much room as a
  stage as high as it's wide would, so the chat under it was gone; one of the bar's lists closed the other as it opened; and the bar
  stayed in full screen, where nothing told of the pointer leaving it. Full screen is one thing for videos and calls now (`full.rs`). Not
  as today's: while a camera has all of the screen, the arrow keys don't go to the next one (there, that ends full screen). With the
  pinned messages open, Escape closes them and also goes back from a large camera (there only the first). Not tried: a camera that's paused, as phones do, a
  real screen or a large one's cost, two fingers on a touchpad, more than three who watch, and Wayland.
- 2026-12-30: E2, eighth piece: a call's screen or camera while its chat isn't open: in the corner of whatever page is, or in a window of its own.
  The corner and that window were the videos' own and are for both now (`corner_slot.rs`, `own_window.rs`): whoever wants the corner first has
  it, a screen that waits is still heard, and a video doesn't wait. `compare/elsewhere.mjs` has all of it in the real program, in a group's
  call with two people in today's app: dragged into another corner, silenced there, over all of the screen and back, beside a video both
  ways round, and its window as it's brought back, closed, turned from a screen to a camera, and gone once they stop or we hang up. Beside
  today's it's the same in the six themes but for letters' edges, what moves and who's just talking; what the window has was looked at in
  the dark one. `corner.mjs`, `film.mjs` and `watching.mjs` pass as before. Not as today's: a window that's over all of the screen stays
  so when it turns to something else. Not tried: a video brought back from its window while a screen has the corner (it's to stop), the
  app's window closed to the tray and opened again during a call, a call that's lost and comes back meanwhile, Wayland.
- 2026-12-30: E2, ninth piece: our own camera, without a window yet. `native/camera` lists the cameras and gives one's pictures as a call sends them, on a
  thread of its own. Linux: V4L2 through `linuxvideo` (0BSD), as today's app has it; what cameras send there (NV12, I420, YUYV, UYVY, JPEG) is
  changed by us. Windows: Media Foundation, which does that itself. It's only looked for when it's needed, as the "N" Windows come without it and
  the app has to start there too. Of what a camera can do, the nearest to 1280 x 720 with 30 a second is taken, as browsers do; larger pictures are
  made smaller. This computer has no camera, and pretending one needs root and stays: `camera/try.sh` starts this computer's kernel in a
  virtual machine (QEMU in Docker) with its two pretend cameras instead, and there they're listed, filmed (60 pictures in 2 s, the right colours),
  busy, and unplugged. In the call (`app/tests/calling.rs`, with a pretend camera): seen by another one at 1280 x 720 and by ourselves mirrored, on only
  in the call it was turned on in, changed to another without a gap in what's sent, looked for again when it's lost, off with its light when
  it's turned off or we leave, and not tried again by itself once it has failed. Not as today's: why a camera that was unplugged can't be replaced
  is said. Not tried: a real camera, one that sends JPEGs but for a file of our own, a call that's lost and comes back meanwhile, and on Windows
  anything but a film from a file (`camera/tests/file.rs`), which GitHub has still to run.
- 2026-12-30: E2, tenth piece: our own camera in the window. `compare/camera.mjs` has the real program in a group's call and in one with somebody,
  beside today's app in all six themes, with a camera that's only there for the scripts (`calling/pretend.rs`, a picture from a file, built with
  `drive` alone) as this computer has none: we see ourselves as in a mirror and the others see us as we are; large, in its own window with
  its name, with the arrows and Escape, without a volume or how much of it comes; it doesn't come along in the corner; turned off, unplugged
  (it's said, and doesn't come back by itself), and off when the same call is joined again. Found by it: after a camera was put in its own window
  or brought back, the message box had the keyboard, as the button pressed was gone, and Escape did nothing; now the call's panel keeps it.
  `watching.mjs`, `elsewhere.mjs`, `calls.mjs` and `groupCalls.mjs` no longer hide today's camera button, and pass one at a time: two of them at once take
  the chats' service over its memory limit, and then what they wait for comes too late. `call/tests/call.rs` once got a first picture in another
  colour than was sent, among all the checks, and not in 20 runs since: not explained. Not tried: a real camera, our own zoomed.
- 2026-12-30: E2, eleventh piece: screens and windows on X11 (`screen/src/x11`); what was planned as one piece is three now. Windows are listed as Chrome does:
  the window manager's list, the ones in front first, without minimised ones, panels and our own. A window is taken from its own picture
  (Composite), so what's in front of it isn't in it, and minimised it stays as it was; the pointer is drawn in, over a window only while nothing
  is between them. X tells what changed (Damage): a screen that's still costs next to nothing. `pic-scale` (already there, for PDFs) makes it
  smaller and `yuv` changes its colours (both BSD-3 or Apache). `screen/tests/x11.rs` has an X server of its own: colours, sizes, how often, painted
  under another window, the pointer, resized, hidden, closed, two monitors. For each picture on this N100: 2 ms for 1080p, 11 ms for 4K made
  1080p, and as much as 9 more for the server to give 4K. Found on the way: a window an odd pixel wide would be made a pixel wider, and
  nothing in it sharp; here the odd row is left out (Windows still does that). Not tried: a real desktop and its window manager, a remote X server.
- 2026-12-30: E2, twelfth piece: what a Wayland desktop asks for itself. `voicaw-desktop` asks its portal (screens and windows, one of them, the pointer drawn
  in), with the code the shortcuts had, now in `portal.rs`; dropping the question closes the dialog. `voicaw-screen` takes the pictures through
  libpipewire, loaded at the first share, with its C interface written out (no build needs its headers): the part a window has in a larger picture,
  another size, either order of colours, no more often than asked, the last one never left out. Only through memory: desktops then fetch it
  from the graphics card themselves; taking it from there directly would be faster, and can come when someone's slow. Tests: the portal with a
  stand-in, and a PipeWire of their own with a stream that stands in for a desktop. `compare/asked.py` is real: Sway, its portal, WirePlumber
  (needs a graphics card's `/dev/dri/renderD*`). Found by it: when what gives the pictures goes, neither the portal nor PipeWire says so, and the share would have
  stood still for good; now it's over after two seconds without a format. `yuv` leaves out the last two rows without a word when the last isn't padded
  like the others. Not tried: GNOME, KDE, their dialog, a window, a screen that's turned (its pictures come as the desktop gives them), an old PipeWire.
- 2026-12-30: E2, thirteenth piece: our screen, sent into the call, without a button yet. What's chosen and the server's limit (`streamLimit`, now read with a
  call's token) are today's, with the same bitrates; a very wide screen is made as wide as one with sixteen to nine, as today, which `voicaw-screen` didn't do.
  It's kept as `Wishes::screen` with what to share: a screen or window, or whatever the desktop asks for (Wayland), which goes on only for as long as somebody
  wants it. Once it's over (closed, ended by the desktop, not allowed any more) it doesn't begin again by itself, unlike a camera; choosing nothing is no
  trouble. We see it too, not as in a mirror. A camera and a screen are sent by the same code (`calling/sending.rs`). `app/tests/calling.rs`, with a pretend screen on a
  LiveKit of its own: seen by the other one as it is, no more often than the server allows, the window closed, another right after, one that's gone, the
  desktop asking. VP8 with a half-size copy needs both sides to be multiples of 4: 450 rows are sent as 448, by WebRTC itself. `compare/camera.mjs` passes as before (dark, light). Not tried: the real
  screen in a real call (with the window, next), another size while it's shared, losing the right to share.
- 2026-12-30: E2, fourteenth piece: our screen in the window. The button is under the list and in the call; it asks which screen or window, with a small
  picture of each, looked at anew every four seconds, and how it's sent. On Wayland the desktop asks which one itself, so there it's only how
  (today's dialog for browsers, with "Your desktop asks"). We see our own at once, as "Your stream", are Live, and it's large, small beside a camera
  and in its own window as somebody else's, without a sound or a quality, and never in the corner. Screens are "Entire screen" or "Screen 1", as
  Electron calls them, but in the app's language. The pictures are taken by X11 as it has them, and by GDI on Windows, as sharing each for a moment
  would draw Windows' border round them all. `compare/screen.mjs` (new): the real program shares a real window and a real screen of its X server, and
  ben in today's app sees it, in all six themes beside today's app; the window closed, closed just before it's shared, the next call, a server
  that allows less, a desktop that can't. The scripts of calls no longer hide today's button. Not tried: Wayland's dialog on a real desktop,
  Windows' small pictures with windows drawn by the graphics card (GitHub only tries a plain one), icons in the list, several screens.
- 2026-12-30: E2, fifteenth piece: a screen's sound. On Linux each other program's stream is recorded by itself (`direct_on_input`, by
  PulseAudio's protocol, which PipeWire answers to as well) and mixed here, in stereo and in step with the clock; ours, and those of whatever we
  started, are never asked for. Neither is what only passes sound on (loopbacks, filters), as the call's voices could be in it, and what it passes on is
  heard already. Today's app makes a virtual microphone and links every program to it with PipeWire's tools, every two seconds; here there's
  nothing left behind by a crash, it works on plain PulseAudio, and a program is heard half a second after it begins at the latest. As today, on Linux it's
  everybody's sound for a window too; on Windows it's the window's program's. The picker has "Share sound", ticked, where the computer can
  (Windows 10 2004 or later); without it the screen's shared all the same, and that's said. Found on the way: PulseAudio says of every program that its
  module owns it, so that's no sign of a loopback; one that belongs to no client is. LiveKit's Rust library doesn't tell the server
  that a sound has two sides, which made them one about every other time: now it does (`patched/README.md`). `sound/tests/others.rs` has PulseAudio and PipeWire of its own,
  with another program, our own sound, one we started and a loopback; `call/tests/call.rs` has the two sides; in `compare/screen.mjs` ben, in today's
  app, hears another program and not himself. Not tried: Windows in a call (GitHub tries the recording by itself), a real desktop's PipeWire with
  many programs. If the sound server is restarted while sharing, the sound falls silent until it's shared anew.
- 2026-12-30: E2's last piece, games on Windows, waits for an answer (Questions): the hook that today's app uses is under the GPL. On with E3.
- 2026-12-30: E3, first piece: the guilds without a window (`client/src/guilds`). As `Directory`, `Guilds` only knows what it's told: `take` has the
  server's lists, `hear` the news, `put` a guild with what's in it, and what's to be asked again comes back as `After`. What's muted counts by the time
  it's asked at, so nothing has to run out by a timer; `next_unmuted` says when to look again. The rail's rules (`rail.rs`) are compared with today's on
  every place each guild and folder can be dropped at (`vectors/guilds.mjs`), and all of it is tried against today's server. Different from today's: after a
  lost connection what's unread is asked for again as well, as it is for people. Found on the way: the server says 1 and not `true` for a role that's everyone's, which
  `Role` couldn't read; its test had `true`.
- 2026-12-31: E3, second piece: the guilds in the app (`app/src/home/guilds.rs`) and on the rail (`app/src/rail/guilds.rs`, `guild_icon.rs`), with the title
  bar's name and picture. A guild opens at the channel it was left at (`Last`), or its first; a channel that isn't there is asked for once more before it's
  left; being put out of the guild that's open, or finding it gone at the start, leads to the friends. Its page is empty until its channels are there,
  and "+" isn't drawn until it does something. Which folders are open is kept with the device's settings, not by server as today: their ids are random. The
  green speaker (we're in voice there) can't be tried before voice channels are; only the grey one was. `compare/guilds.mjs`: the rail beside today's in all six themes, within a step of
  colour and a pixel, and what others do being seen at once. Its bar wasn't compared with today's, which only its desktop app has: looked at only.
- 2026-12-31: E3, third piece: what's done with guilds on the rail (`app/src/rail/menus.rs`, `rail/dragging.rs`, `guild_dialogs.rs`). A guild's menu is
  without Guild Settings, Leaderboard and Audit Log until there's something for them to open. Links to copy are in a field that's only read and copied
  (`Editor::fix`). A browser has a window for picking any colour; here it's in the dialog (`colour_picker.rs`: a square, a bar and the code; the arrow
  keys move in both), to be used for roles too. In today's Folder Settings the swatch for it is 8 px lower than the others, by a label's margin: here it's
  in line. What's dragged onto something shrinks as today's, but not a badge on it. `compare/rail.mjs`: beside today's in all six themes, and everything
  tried on a real server: read, muted, copied, left, made, joined, invited with a limit, a guild's own link, dragged beside, onto, into and out of,
  and a folder that's taken apart on another device closing its menu and settings. `drive.mjs` can hold the mouse's button now (`grab`, `drop`).
- 2026-12-31: E3, fourth piece: a guild's list of channels (`app/src/channels.rs`, its menus in `guild_menus.rs` with the rail's). `Route::Guild` says which
  thread is open, as today's address does. Which categories are closed is in the settings of this device. What a menu can't do yet isn't in it.
  A row is half a pixel less high than today's (35, not 35.5): GPUI puts text on whole pixels. `compare/channels.mjs`: beside today's in all six
  themes, and tried on a real server: read, muted, told of everything, copied, opened, closed, deleted, somebody coming to talk, a channel that's gone closing
  its menu. The host had no file watches left (editors have them), so today's app is served without watching its source there (`E2E_STILL`).
- 2026-12-31: E2, games on Windows, first half: `voicaw_desktop::games`, for the Games tab now, and for E6's overlay and "Playing X". Read from Steam's own
  lists and this computer's processes, asking nobody. Windows is asked itself, not through PowerShell as today's app does; a game that guards against
  cheating may hide where its program is, and is then known by the program's name, as today. Tried here with a process that says it's a game,
  on Windows only compiled so far.
- 2026-12-31: E2, games on Windows, second half: a game's own pictures. Today's helper and OBS's files are used as they are, as programs of their own in
  `game-capture` beside ours. `Sharing::start_game` has the window's pictures first and then the game's in the same share, on the same thread and
  through the same drawing, so size and rate are kept to in one place. Which windows are games' is known from the processes of the windows
  listed anyway, without asking the helper. Pictures with more light than usual screens have (HDR) are turned into usual ones, the brightest cut off.
  The Games tab was looked at beside today's in all six themes (`compare/games.mjs`), where a pretend game is found, but only its window can be shared.
  On GitHub's Windows a test plays a game of its own, with the real helper and hook (`screen/tests/windows.rs`): the step is ticked once that has passed.
  Real games, full screen ones above all, and those that guard against cheating have to be tried by somebody on a Windows PC.
  `only_those_with_the_key_hear_and_see` (`call/tests`) failed once in the full run, one colour of the first picture 5 off where 4 is allowed, and then passed
  five times in a row: nothing of it was changed. To be looked into if it comes back.
- 2026-12-31: E3, fifth piece: a text channel without a window. It's one more kind of chat (`With::Channel`), so that the page, its box and its list are those of
  other chats. Its `Timeline` is in order of time and then of number, as what's brought in from elsewhere is old but has new numbers (`Chat::timeline` gives the right one).
  Somebody brought to a message from long ago gets the page around it, and until they're back at the newest nothing new is added, as today.
  What the server says besides a text (`Plain`) is kept as it said it, so that previews can be hidden and shown again without asking. Previews of links are the
  server's there, checked as those of others in encrypted chats are. Not there yet: threads, bots' buttons and answers only we see, and whose words an archive's are, each with its own piece.
  `only_those_with_the_key_hear_and_see` failed again beside the check for Windows: with a busy processor any of the call's tests may, another one each time,
  as they hear and see what's sent as it happens. The tests are as they were; they're to run by themselves (`cargo test -p voicaw-call`), after what compiles.
- 2026-12-31: E3, sixth piece: a text channel's page (`compare/channel.mjs`, beside today's in all six themes). It's the page of other chats under a header of
  its own. Whose guilds, roles and members there are is shared with the messages (`Home::shared_guilds`), so a name's colour and what one may do follow at once.
  Only text channels open: voice, list, document and NSFW ones are empty pages until their pieces, and so is what's said when a thread is begun. A webhook's or
  a person's card, and Block Webhook in the menu of its name, come with the cards.
  GPUI's blur is half of what a style sheet calls one: every shadow was twice as wide as today's, now they're the same (`ui::falls`).
  A poll whose votes were hidden could still say so after it was over. As in today's app, a channel that's left before its messages are there isn't read.
  The Windows build failed at the game's pictures (`shares_what_a_game_draws`): the first one was black, as OBS's hook tells of its picture before there's
  anything in it. The first one of each is let go now; the test is as it was. Today's app has likely the same black moment when a game's shared.
- 2026-12-31: E3, seventh piece: GIF sites' pages and taking previews away (`compare/channel.mjs`, in all six themes). That a page is a GIF is only believed
  of a server, for guilds' messages: previews sent in encrypted chats are read as before. Like today's app, a GIF waits to be asked for by the same setting as
  Klipy's, and says which site it's from. The × beside a preview asks first, unless Shift is held, and the menu doesn't. The script has another site of its own behind
  a proxy, with a certificate only that run trusts, as the app asks nothing of this computer.
- 2026-12-31: E2's games are ticked: on GitHub's Windows the real helper and hook gave a game's own pictures (`shares_what_a_game_draws`, build of `8c6bcbe1`).
  Real games still have to be tried by somebody on a Windows PC.
- 2026-12-31: E3, eighth piece: mentions and guilds' own emoji (`compare/mentions.mjs`, beside today's in all six themes). What a message can name of guilds is in
  `client/src/guilds/named.rs`. Offered are those who see the channel, asked for again whenever that may have changed, and all members until it's known. A channel
  that isn't known makes the app ask for all guilds, once per login. Guilds' emoji can be used in every chat, and one that was deleted shows as its name.
  Pictures of emoji are fetched for the size they're drawn at: large ones were blurred before. `@everyone` was never marked, though the server said it was told.
  Today's picker makes what leads to its kinds of emoji greyer until the pointer's on them, which GPUI can't do to pictures: they're only paler here, as before.
- 2026-12-31: E3, ninth piece: the list of members (`compare/members.mjs`, beside today's in all six themes). Who's in it, and under what, is in
  `client/src/guilds/people.rs`. Everybody has a row, for the keyboard, but only those near what's in sight are drawn. Sharing a screen in a guild now comes before
  what somebody's playing, on the Friends page and among direct messages too. Pressing somebody does nothing until their card's there.
  Until now nobody's status or activities changed while the app was running, in direct messages neither: the server says whose they are as text, not as a number,
  and that was passed over. The test had it as a number; it has it as the server says it now (`person_in`).
  The scripts' second press right after a first was lost when the computer was very busy (Vote, Send): most likely the button wasn't drawn as ready yet. By itself
  each passes, so they're not to be run beside too much.
- 2026-12-31: E3, tenth piece: somebody's card (`compare/card.mjs`, beside today's in all six themes), from the lists of a guild's and a group's members and from
  names and pictures in messages, a webhook's too. It's one view (`app/src/card`), shown by the frame as menus are, which gives the keyboard back afterwards.
  Names, pictures and mentions in messages have the menu of whoever they are, with Block Webhook in a webhook's. What the server says of somebody's level is
  asked for as the card opens, and again when the list has something else for them. Not there yet: bots' commands on it (the next piece), an archive's author
  (importing), who came and went in a channel (Guild Settings), and the full profile from its picture and names (E5), as cards from calls.
- 2026-12-31: E3, eleventh piece: what bots send (`compare/buttons.mjs`, beside today's in all six themes and the compact layout, with a bot that answers). What's
  in it and what's asked is in `client/src/bots.rs`; the buttons and selects are `app/src/messages/parts.rs`, a form `app/src/bot_form.rs`. Lists and forms can be used
  with the keyboard. What a bot says to one person is kept apart from the timeline (`Id::Private`), as it's never in a page, and goes when the app is closed or it's dismissed. Different:
  once a bot changes what's chosen at first in its message, the select shows that; today's keeps the old one until it's drawn anew. Today's three wrong looks are under Questions.
  GitHub's Windows tests of `c6505854` ended in the middle of the calls' (`tests/calling.rs`, exit code 0xc0000409, nothing said why); that commit changed nothing of
  calls, and the ones before it passed. Run again it passed, so something in a call can end the program on Windows now and then: to be looked for if it comes back.
- 2026-12-31: E3, twelfth piece: bots' commands (`compare/commands.mjs`, beside today's in all six themes, with two bots that answer): the list for "/", the message box
  as the command's fields, and Apps in a message's menu and on a member's card. What's asked and sent is in `client/src/commands.rs`; the rest is `app/src/commands`.
  Different: Escape closes a bot's suggestions first and only then leaves the command; typing on after one was picked asks the bot again; a number's field takes any
  text and says "Not a number", without the browser's little arrows; and a menu that's open already doesn't get commands that arrive meanwhile, only the next one.
  A member and a role with the same number (the server's question above) are told apart in the field here, but not in what the server is sent.
  Wide icons in buttons were drawn smaller than today's, everywhere: they're as high as they should be now.
- 2026-12-31 (E3, thirteenth piece): threads. A thread is beside its channel, in the member list's place, or has all of the page (`?thread=4&full=1` in the page's
  path, so going back and forward works as in today's app); above its first message are its name, who started it and the message it started from. They're
  started from a message's menu (called what the message starts with), from the + and from the list under the header's new button, and have a line under
  their message or a row of their own. Joining, leaving, renaming, archiving, copying and deleting are in the thread's menu. What's asked of the server is in
  `client/src/guilds/requests.rs`, the rest in `app/src/threads`; `node native/compare/threads.mjs` puts it beside today's app and tries it. A thread is a chat
  of its own (`ChatPane`), so whatever works in a channel works there. Later: a video that goes on in the corner stops when its thread is deleted (with voice channels).
- 2026-12-31 (E3, fourteenth piece): searching a guild. It's the box that searches a chat (`app/src/talk/search.rs`) with somewhere else to look: the server, which
  reads along in guilds (`client/src/chat/in_guild.rs`), and with `in:`, `has:embed` and each message's channel. A guild now has one page for all of its
  channels, as in today's app, so that the box and what was found stay while going from one to another; jumping to a message leaves a thread open that's
  beside its channel. `node native/compare/guild-search.mjs` puts it beside today's app and tries it. Pinned messages have people's names in their role's colour now
  too. Later: what's found in NSFW channels is only counted, until those can be opened; and a message found in a voice channel's chat can't be jumped to
  until that has its page.
- 2026-12-31 (E3, fifteenth piece): making, changing, copying and deleting channels and categories. They're opened from the guild's menu, the menu of the
  room under the channels, a channel's or a category's own, and the gear and the plus beside them (`app/src/channel_dialogs.rs`; what's sent is in
  `client/src/guilds/making.rs`, which says only what isn't as it was). A voice channel has its bitrate, how many can be in it and its region there. A
  form's dialog can have a button at its other end now, and other buttons in the place of all of them. `node native/compare/channel-dialogs.mjs` puts them beside
  today's app and tries them. The dialogs have no tabs yet: those come with permissions and webhooks. Where a dialog is about a channel or a category that's deleted
  somewhere else, it closes; today's stays open and then says that it's not found. The bar beside the channels in earlier comparisons was only there in the
  program that's driven (its name for the driver was inside what's scrolled); nobody else had it.
- 2026-12-31 (E3, sixteenth piece): who may do what in a channel or a category, on a second page of their dialogs (`app/src/channel_dialogs/overrides.rs`,
  `client/src/guilds/overrides.rs`): private or not, for each role and person what's denied, left as it is or allowed, and "Sync now" for a channel that isn't
  as its category any more. What's pressed is shown at once and sent one after another, so two quick presses don't undo each other, as they can in today's app
  (each says all that's said of somebody, from what it last had back), and closing the dialog loses none; if the server refuses, it's as it was and says why.
  The row of tabs is a part of its own (`app/src/tabs.rs`), which the screen picker's uses too. A dialog can become wider while it's open.
  `node native/compare/channel-permissions.mjs` puts it beside today's app, as somebody who isn't the owner, and tries it. The vectors for "in step" said "user"
  where the server says "member"; corrected.
- 2026-12-31 (E3, seventeenth piece): a channel's webhooks, on a third page of its dialog (`app/src/channel_dialogs/webhooks.rs`, `client/src/guilds/webhooks.rs`):
  made, renamed, given a picture, their address copied, deleted. Whoever may change only those has the gear and Edit too, and sees nothing but them. The
  cropper gives a GIF whole with the part that was cut out, as the server then cuts it itself and it goes on moving; everything else is cut here. A webhook's
  token isn't in anything that's logged. "Remove picture" is in Bootstrap's blue, as today (`Kind::BlueLink`), not the theme's link colour.
  `node native/compare/webhooks.mjs` puts it beside today's app and tries it, also sending something to a copied address.
- 2026-12-31 (E3, eighteenth piece): dragging channels, and categories with theirs, to another place in the list (`app/src/channels/dragging.rs`,
  `client/src/guilds/moving.rs`). It's moved at once and then saved; what the server refuses goes back. A drop is no click on what's under it. What's dragged
  is drawn last, in a box exactly as high as the lines: GPUI counts whatever lies past a scrolled list's lines as its length, padding and all, and gave a list
  that fits a scroll bar. Two small things are other than today: when the list scrolls at its edge, what's dragged stays under the pointer (today it's left behind
  by as much as was scrolled), and the line under it doesn't light up. `node native/compare/channel-drag.mjs` holds each beside today's app and tries them on
  the server.
- 2026-12-31 (E3, nineteenth piece): being in a voice channel. Pressing one is being in it; `Calls` holds which (`client/src/calls/channel.rs`), beside the
  calls, as it's always one or the other. The bar says how it's connected and leads to it, whoever talks has a ring in the list, pressing them is how loud they
  are and pressing their picture their card (`app/src/channels/talking.rs`). A lost one is joined again for five minutes, and after 15 s of LiveKit's own
  tries; the rules for that moved here from `voicaw-call`, where nothing used them. Being moved, another region and another bitrate are followed. LiveKit's Rust
  library can't change the bitrate of what's sent already, so the voice is sent anew, with a gap of a moment. A voice that can't be sent because the
  connection has just gone isn't a broken microphone any more, which left people muted once they were back; it's the same in calls.
  `node native/compare/voice-channel.mjs` puts it beside today's app and tries it, also cutting the way to the call server. Not tried: that a camera comes back on after
  a lost connection. The page itself, its chat and moving people come next.
- 2026-12-31 (E3, twentieth piece): a voice channel's page (`app/src/calling/channel_page.rs`), in place of an empty one: everybody as tiles, cameras as large as
  they fit (`client/src/tile_fit.rs`), whoever has none under them, all in a row under something large, and joining it or what's pressed inside. What it has
  in common with a call's panel (which cameras are seen, the large one, how loud somebody is, the keys) moved from there to `app/src/calling/people.rs`, and what
  it has in common with the channel list to `in_voice.rs`. How many tiles go beside each other is only known once the room for them is, so they're made then
  (`fitted`). When there are more than fit, today's app cuts off the top of the first ones, as it centres them; here they're scrolled from the first. The
  note that a screen is in its own window may break a word earlier than today's. `node native/compare/voice-page.mjs` puts it beside today's app in
  all six themes and tries it. The bell in a channel's header is called `mute-channel` for the checks, as the microphone is `mute` on the same page.
  The web player's test on Windows counted a program of the build's own as one of the player's, as its number had been another's before
  (`vctip.exe`, once on GitHub): it now also looks at when each was started.
- 2026-12-31 (E3, twenty-first piece): what's written in a voice channel, beside its page in the member list's place (`app/src/channel.rs`). Which page is open
  says so too (`Route::voice_chat`, today's `?chat=1`), so the list's button, the header's, the bar's and a message that was found all lead to it, going back
  works, and it's only read, and marked as read, while it's open. The next voice channel opens as the last was left (`shows_voice_chat`). The bar's and the
  list's button say when there's something new. There are no threads there, as today. What it looks like beside a channel it shares with a thread
  (`app/src/side_pane.rs`); the line under a thread's name was 5 px too far to the left. `node native/compare/voice-chat.mjs` puts it beside today's app in all six themes and tries it; the older scripts no longer
  hide its buttons in today's.
- 2026-12-31 (E3, twenty-second piece): taking somebody from one voice channel to another by dragging them in the list (`app/src/channels/carrying.rs`), for the
  owner and administrators, and never a bot. Their row dims, a copy of it goes with the pointer over everything, and the voice channel it's over is outlined; the
  server moves them and their own app follows. If it refuses, a notice says so. The step said "from their menu" as well, which today's app doesn't have.
  `node native/compare/voice-move.mjs` puts it beside today's app in all six themes and tries it.
- 2026-12-31 (E3, twenty-third piece): soundboards (`app/src/soundboard.rs`, `soundboard/panel.rs`, `client/src/soundboard.rs`): the button in the bar and on a voice channel's
  page, its panel with the guild's sounds and those of the others, trying one alone, what others play and come with, and whose it was on their tile. Each kind is as loud as
  `Settings::voice` says, which can be chosen with E5; choosing one's own join sound comes with one's profile, adding sounds with Guild Settings.
  Two older faults came out of it. On PulseAudio only one thing at a time could play: all streams had the same `sync_id`, so while a call played, the app's own
  sounds and anything else were refused (`sound/src/pulse.rs`). And sound with one channel was 3 dB quieter than in today's app, voice messages too (`decoder/src/sound.rs`).
  `node native/compare/soundboard.mjs` compares and tries it all, through a sound server of its own. That playing too often says nothing wasn't tried: the throwaway server has no limits.
- 2026-12-31 (E3, twenty-fourth piece): Watch Together on a voice channel's page (`client/src/watch_party.rs`, `app/src/watch_party.rs`, `watch_party/player.rs`,
  `watch_party/panel.rs`): its button, what's on, and YouTube's player kept where the server's clock says, with our own controls; everybody's play, pause, seek
  and skip, and how loud it is only here. YouTube's page isn't in a frame here, where it doesn't listen to messages, so the web view's process can now run
  something in its page and ask it things (`Ask::Run`, `News::Answer`), and the player's own functions are called; nobody can press or focus YouTube's page itself. A slider can now
  say when it's let go. Away from the page it plays on unseen: the corner and its own window are the last piece, adding videos the next. With two
  checks running at once the web view three times took more than ten seconds to open its page. Watched once, it waited 3 s for the disk while its libraries were
  read, and opened; the longer ones didn't come back to be watched. Alone it takes one or two seconds.
  `node native/compare/watch-party.mjs` puts it beside today's app in all six themes and tries it with a stand-in for YouTube (`compare/youtube.mjs`), and with
  `--youtube` with YouTube's own. On Windows it's built and the web view's test asks a page things, but the player itself was only tried on Linux. The older scripts no longer hide its button in today's.
- 2026-12-31 (E3, twenty-fifth piece): adding to Watch Together, beside its player (`app/src/watch_party/side.rs`, `search.rs`, `queue.rs`): a link is added, words are searched for on
  YouTube (the server asks; only the small pictures come from YouTube, and none if Settings → Privacy has it wait), what comes next can be dragged into another order and
  taken out as one's permissions say, and what everybody did. The step was split: the guild's media server is one of its own, as its videos need another player than YouTube's.
  `node native/compare/watch-queue.mjs` puts it beside today's app in all six themes and tries it.
  Found meanwhile: WebKitGTK asks the desktop's portal (`xdg-desktop-portal`) before it opens anything. Where that's installed but can't start, as on this computer without
  a desktop, it waits 25 seconds, and so do videos in messages. Without a session bus, as in the checks, it takes one to four seconds. Nothing but keeping it off the bus
  avoids it, which may also stop it from keeping the screen awake, so it's left as it is.
  GitHub's Windows build of the piece before failed on a client test that compared JSON as text: GPUI has the fields keep their order, so built together they come in another one.
  The test reads it now, and the client's tests are run both by themselves and built together with GPUI (`cargo test -p voicaw-client -p voicaw-app`) before each push.
  `watching` failed three times with the computer busy, once in this app (somebody's camera wasn't large within 10 s), and passed on a quiet one. Why it was late isn't known.
- 2026-12-31 (E3, twenty-sixth piece): the guild's media server in Watch Together: a switch between it and YouTube, what a search of it found with its posters, a show's episodes
  and back, links to its own page, and what its videos are in the queue (`client/src/watch_party.rs`: `Video`, `Media`, `MediaServer`; `app/src/watch_party/search.rs`, `side.rs`).
  Playing them is a step of its own: what the media server has to convert comes as HLS, which our FFmpeg wasn't built to read. The app is to fetch its pieces itself and hand them
  to the decoder one after the other, starting again at the right one after a jump, so FFmpeg only needs its reader for MPEG-TS, and still no network.
  `node native/compare/watch-media.mjs` puts it beside today's app in all six themes and tries it with a stand-in for Jellyfin (`compare/jellyfin.mjs`). The stand-in's own
  posters can't be shown (it's on this computer, which the app doesn't ask), so both apps get one of YouTube's pictures. No real media server was asked yet.
- 2026-12-31 (E3, twenty-seventh piece): the media server's videos play in Watch Together, in step with the others (`app/src/watch_party/screening.rs`, told what to do by the
  same `Follower` as YouTube's player). One it gives as it is plays as a message's video does. One it has to convert comes as HLS: `client/src/attachment/reel.rs` reads the list
  and fetches the pieces, up to 30 seconds ahead and one at a time, as the server converts them in that order; the decoder takes them one after the other (`Pieces`,
  `Files`, `Open::Pieces`) and opens again at the right one after a jump, so nothing before it is converted. When a piece is comes from the list and its first picture, not
  from its own clock, which begins anew when the server does. FFmpeg gained its reader for MPEG-TS and nothing else. Lists that are still growing, encrypted or of MP4 pieces
  aren't played; none of the servers gives those for what ours asks. The addresses have the server's token in them: they're in no error and no `Debug`.
  `node native/compare/watch-film.mjs` has both apps play a film that gets brighter each second and reads from their windows which second is on, in all six themes, with the stand-in;
  with `--real` it did the same with Jellyfin 10.10.7, Jellyfin 12.2 and Emby 4.8.11 (`e2e/mediacontainers.mjs`), as they are and converted. For that a program built with
  `drive` may ask this computer if `VOICAW_DRIVE_OUTSIDE` is set; no other has that in it. On Windows it's built and the decoder's tests run, but no film was watched there.
- 2026-12-31 (E3, twenty-eighth piece): Watch Together away from its channel's page (`app/src/watch_party/away.rs`): small in the corner, one at a time with a call's screens and
  messages' videos, or in a window of its own. It's one player that moves, so unlike today's it doesn't start again when it's popped out or brought back; it's also made without the
  page, when something's put on while another one is open. Closed in the corner, it stays away until its channel's page is opened. The note in its place is as large as the player:
  today's is 16 px higher in a narrow window, so that what's under it jumps. A film taken away while it played went on by itself, unseen but heard: GPUI's
  `Context::on_next_frame` keeps whoever asks alive, and a film asks at every frame (`app/src/video.rs` holds itself weakly there now). The piece before this one had that too.
  `node native/compare/watch-away.mjs` puts it beside today's in all six themes and tries it, with a film whose brightness says which second is on, its sound, and a stand-in for
  YouTube. On Windows it's only built. The test of a film's pieces failed now and then on a busy computer: its site didn't bear a connection that was given up before it asked.
- 2026-12-31 (E3, twenty-ninth piece): sounds sent as files have their player (`app/src/sound_player.rs`). What it has in common with voice messages, playing, seeking, the speed and
  one at a time, moved out of `voice.rs` into `app/src/track.rs`; a voice message is still fetched whole, a file is streamed as videos are, and is as loud as they are. Another
  one that starts takes this one's decoder away, but not where it was. Which types are sounds is what Chrome said of each (`client/src/attachment/kind.rs`), without playlists,
  which it would take but not play. Webhooks' and bots' sounds have the same player instead of the voice messages'. File boxes, players and voice messages are on lines of their
  own, without the space or line break typed beside them. What they're called is still copied with the text. A sound's length goes along when it's sent; AIFF and WMA files, which had no type here, get theirs.
  `node native/compare/sounds-sent.mjs` puts them beside today's in all six themes and tries them in all seven formats, `voice.mjs` one that can't be had at first, and
  `attaching.mjs` compares types and lengths with Chrome's. None of it was listened to: the checks go by how far each is, without speakers.
- 2027-01-01 (E3, thirtieth piece): a chat is read only while the app is in front (`app/src/messages/reading.rs`): what's shown meanwhile waits, only the latest of it, and is sent when
  somebody's back, or never if the chat was left. Until then what's open has its dot and its badges like any other (`set_in_front` of `Directory` and `Guilds`). In front means
  the app's own window: one with a film or a camera in it doesn't count, as today. Every 15 s the app asks for how long the computer wasn't used and whether it's locked
  (`desktop/src/idle.rs`: X11's screen saver and the system's session, Windows' last input and which desktop has the keyboard; nothing on Wayland), and the server's told with
  the presence (`awayMs`), up to 15 s late. Whether somebody's shown as idle still goes by the app alone. Taking a chat's notifications down once it's read comes with them (E6).
  A hint stayed when the pointer left the window straight from what it belongs to, as GPUI only looks when the pointer moves inside: it's told now (`frame.rs`, `hears_leaving`).
  `node native/compare/away-read.mjs` puts an open chat and channel behind another window beside today's in all six themes and tries it, with a second device of the same person.
  On Windows it's only built: nobody locked one. On Linux it was tried with a screen and a bus of the test's own, not with a desktop's lock screen.
- 2027-01-01 (E3, thirty-first piece): Guild Settings opens from the guild's name and from its menu on the rail (`app/src/guild_settings.rs`, a file for each page in the
  folder beside it, what's asked in `client/src/guilds/settings.rs`), with the pages that are there so far: overview, invites, bans and deleting the guild. Who may only change what comes
  with the next pieces doesn't see it yet. The list follows what somebody may do while it's open. The app crashed when an icon was sent, as that didn't run where the network
  does; the client's tests, which all wait there, couldn't see it, so its own test waits outside of it. `node native/compare/guild-settings.mjs` puts the pages beside today's in all
  six themes and tries them, also as somebody who isn't the owner.
- 2027-01-01 (E3, thirty-second piece): a guild's roles (`app/src/guild_settings/roles.rs`, `client/src/guilds/roles.rs`): the list, by the arrows or dragged, and what there is to
  change about one. Its buttons stay at the page's end. The colours to pick from are a part of their own now (`app/src/colour_row.rs`), as a folder of guilds has them too.
  `node native/compare/guild-roles.mjs` puts them beside today's in all six themes, as somebody who isn't the owner, and tries them.
