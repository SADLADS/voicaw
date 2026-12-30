// A message as today's app shows it: its own component (MessageContent), or a chat's (MessageList), as HTML, and a page with its styles to put it in.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { JSDOM } from 'jsdom';
import { createServer } from 'vite';

const root = fileURLToPath(new URL('../..', import.meta.url));
const read = (path) => readFileSync(join(root, path), 'utf8');
const css = (name) => read(`client/src/assets/css/${name}.css`);
const icons = JSON.parse(read('native/assets/icons.json'));
const bell = `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${icons.bell[0]} ${icons.bell[1]}"><path d="${icons.bell[2]}"/></svg>`)}`;

// Runs `draw` with what loads today's parts and what puts one in a page and gives its HTML.
async function withToday(draw) {
  const vite = await createServer({
    root: join(root, 'client'), configFile: false, appType: 'custom', logLevel: 'error', esbuild: { jsx: 'automatic' },
    optimizeDeps: { noDiscovery: true }, server: { middlewareMode: true, hmr: false, ws: false, watch: null },
  });
  try {
    // Its settings are only read in a page.
    const { window } = new JSDOM('<div id="root"></div>', { url: 'http://localhost', pretendToBeVisual: true });
    for (const name of ['window', 'document', 'localStorage', 'navigator', 'location', 'HTMLElement', 'Element', 'Node', 'MutationObserver', 'requestAnimationFrame', 'cancelAnimationFrame']) {
      Object.defineProperty(globalThis, name, { value: name === 'window' ? window : name.endsWith('Frame') ? window[name].bind(window) : window[name], configurable: true, writable: true });
    }
    Object.defineProperty(window.navigator, 'language', { value: 'en-GB' });
    window.matchMedia = () => ({ matches: false, addEventListener() {}, removeEventListener() {} });
    globalThis.getComputedStyle = window.getComputedStyle.bind(window);
    globalThis.ResizeObserver = class { observe() {} disconnect() {} };
    const load = (path) => vite.ssrLoadModule(path);
    const [React, { createRoot }, { flushSync }, { MemoryRouter }] = await Promise.all([import('react'), import('react-dom/client'), import('react-dom'), import('react-router-dom')]);
    const { buildEmojiIndex } = await load('/src/emoji/emojiIndex.js');
    const { EmojiContext } = await load('/src/emoji/emojiContext.js');
    const { ChannelMentionContext } = await load('/src/contexts.js');
    const data = JSON.parse(read('node_modules/@emoji-mart/data/sets/15/twitter.json'));
    // Their sheets are only made for the site: each has its own picture instead.
    const index = { ...buildEmojiIndex(data), sprites: new Map() };
    const h = React.createElement;
    const drawn = [];
    const html = (shown) => {
      const channels = { channels: { 5: { id: 5, guildId: 1, name: 'general', type: 'text' } } };
      const place = window.document.body.appendChild(window.document.createElement('div'));
      drawn.push(createRoot(place));
      flushSync(() => drawn.at(-1).render(h(MemoryRouter, null, h(EmojiContext.Provider, { value: index },
        h(ChannelMentionContext.Provider, { value: channels }, shown)))));
      return pictured(place.innerHTML);
    };
    const pictured = (shown) => shown
        .replaceAll(/src="\/emoji\/([^"]+)"/g, `src="file://${root}/node_modules/@twemoji/svg/$1"`)
        .replaceAll('https://s3/emojis/12', bell);
    const all = await draw({ load, h, html, pictured });
    // Times that count would go on.
    flushSync(() => drawn.forEach((root) => root.unmount()));
    return all;
  } finally {
    await vite.close();
  }
}

// Today's component as HTML.
export function today(texts) {
  return withToday(async ({ load, h, html }) => {
    const { MessageContent } = await load('/src/components/MessageList.jsx');
    return texts.map((text) => `<div class="message">${html(h(MessageContent, {
      msg: { id: 1, plaintext: text, mention_everyone: true, reactions: [] }, user: { id: 1 }, s3Endpoint: 'https://s3',
      reactionNames: { 1: 'Me', 7: 'Ann Smith' }, mentionRoles: { 3: { name: 'Admins', color: '#e67e22' }, 4: { name: 'Mine' } }, myRoleIds: [4],
    }))}</div>`);
  });
}

// All of today's list (MessageList), of app/examples/messages.json: with pictures, then compact.
// `more`: what else it's given.
export function todaysList(messages, newFrom = null, privacy = {}, more = {}) {
  return withToday(async ({ load, h, html }) => {
    localStorage.setItem('privacy', JSON.stringify(privacy));
    const { default: MessageList } = await load('/src/components/MessageList.jsx');
    const { ConfigContext, ReaderContext, ImageViewerContext } = await load('/src/contexts.js');
    // Files that are here already, as nothing's fetched: each is what it's called there.
    const { seedAttachmentCache } = await load('/src/services/attachmentCache.js');
    for (const [, url, about] of messages.flatMap((of) => [...(of.text ?? '').matchAll(/\]\((https:\/\/s3\/uploads\/([^)]*))\)/g)])) {
      const small = new URLSearchParams(url.split('#')[1]).get('p');
      if (small) seedAttachmentCache(`poster:https://s3/uploads/${small}`, `https://pictures.test/${small}`);
      if (/^(wide|small|tall)\.bin/.test(about)) seedAttachmentCache(url, `https://pictures.test/${about.split('#')[0]}`);
    }
    const { mergeProfiles } = await load('/src/utils/profiles.js');
    const { setMessageDisplay } = await load('/src/utils/messageDisplay.js');
    const forged = JSON.parse(read('client/src/i18n/en-GB/groups.json')).groups.messages.forged;
    mergeProfiles([{ id: 1, username: 'me', display_name: 'Me' }, { id: 7, username: 'ann', display_name: 'Ann Smith' }, { id: 42, username: 'émile' }, { id: 2, username: 'bob' }]);
    const list = messages.map((of, index) => ({
      id: index + 1, sender_id: of.by, sender_username: of.name, timestamp: of.at, plaintext: of.forged ? forged : of.text, edited: of.edited,
      status: of.status, pinned_at: of.pinned ? 1 : null, unsigned: of.unsigned, unverified: of.forged, misplaced: of.misplaced,
      link_embeds: of.embeds,
      reactions: (of.reactions ?? []).map(([user_id, emoji], n) => ({ id: n, user_id, emoji })),
      ...(of.call && { system: 'call', content: JSON.stringify(of.call), recipient_id: of.by === 1 ? 7 : 1 }),
      ...(of.pinned_it && { system: 'pin', parent_message_id: 1 }),
      ...(of.ended && { system: 'poll_end', parent_message_id: 1, parent_plaintext: of.ended, parent_timestamp: 1766563000, poll_reactions: of.votes.map((one) => ({ ...one, user_id: one.by, timestamp: one.at })) }),
      ...(of.log && { system: true, text: of.says }),
      ...(of.answers && {
        parent_message_id: of.answers, parent_plaintext: of.result ? null : messages[of.answers - 1]?.text ?? null, parent_system: of.result ? 'poll_end' : null,
        parent_sender_id: messages[of.answers - 1]?.by ?? null, parent_username: messages[of.answers - 1]?.name ?? null,
      }),
    }));
    const nothing = () => {};
    return ['cozy', 'compact'].map((display) => {
      setMessageDisplay(display);
      return html(h(ConfigContext.Provider, { value: { s3Endpoint: 'https://s3' } }, h(ReaderContext.Provider, { value: {} }, h(ImageViewerContext.Provider, { value: {} }, h(MessageList, {
        messages: list, newFrom, user: { id: 1 }, hasMore: false, loadMoreMessages: nothing, s3Endpoint: 'https://s3', setHoveredMsgId: nothing, onShowEdits: nothing, onToggleReaction: nothing, onRetrySend: nothing, onVote: nothing, onEndPoll: nothing, canAddReactions: false, onJumpToMessage: nothing, onShowPins: nothing,
        reactionNames: { 1: 'Me', 2: 'bob', 7: 'Ann Smith' }, nameColors: { 7: '#e67e22' }, canReply: false, ...more,
      })))));
    });
  });
}

// Today's emoji picker as HTML, with this searched for in it.
export function todaysPicker(wanted) {
  return withToday(async ({ load, h, html }) => {
    const { default: EmojiPicker } = await load('/src/components/EmojiPicker.jsx');
    const shown = html(h(EmojiPicker, { onSelect() {}, onClose() {} }));
    if (!wanted) return shown.replaceAll('emoji-loading', '');
    const box = [...window.document.querySelectorAll('.emoji-picker-search')].at(-1);
    Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value').set.call(box, wanted);
    box.dispatchEvent(new window.Event('input', { bubbles: true }));
    await new Promise((done) => { setTimeout(done, 50); });
    box.setAttribute('value', wanted);
    const { outerHTML } = box.closest('.emoji-picker');
    return outerHTML.replaceAll('emoji-loading', '').replaceAll(/src="\/emoji\/([^"]+)"/g, `src="file://${root}/node_modules/@twemoji/svg/$1"`);
  });
}

/** Today's emoji picker with its GIFs, as HTML: before any may be shown, those that are liked, and the favourites. `folder`: where their pictures are. */
export function todaysGifs(gifs, favorites, folder) {
  return withToday(async ({ load, h, html }) => {
    localStorage.setItem('privacy', JSON.stringify({ gifs: false }));
    const { default: api } = await load('/src/utils/api.js');
    api.defaults.adapter = async (config) => ({ data: config.url === '/gif-favorites' ? { favorites } : { gifs, next: null }, status: 200, statusText: '', headers: {}, config });
    const { default: EmojiPicker } = await load('/src/components/EmojiPicker.jsx');
    const { ConfigContext } = await load('/src/contexts.js');
    html(h(ConfigContext.Provider, { value: { s3Endpoint: 'https://s3', gifsEnabled: true } }, h(EmojiPicker, { onSelect() {}, onGif() {}, onClose() {} })));
    const picker = window.document.querySelector('.emoji-picker');
    const shown = () => picker.outerHTML.replaceAll('https://static.klipy.com/', `file://${folder}/`);
    const press = async (what) => { what.click(); await new Promise((done) => { setTimeout(done, 100); }); return shown(); };
    const warning = await press(picker.querySelectorAll('.emoji-picker-tabs button')[1]);
    const liked = await press(picker.querySelector('.gif-picker-warning button'));
    return { warning, liked, favourites: await press(picker.querySelectorAll('.gif-picker-views button')[1]) };
  });
}

/** Today's dialog for a poll: a new one, or `text`, to be changed; with what's typed in it: { question, answers }. */
export function todaysPollDialog(text, typed) {
  return withToday(async ({ load, h, html, pictured }) => {
    const { default: PollDialog } = await load('/src/components/PollDialog.jsx');
    const { parsePoll } = await load('/src/utils/pollMarkup.js');
    html(h(PollDialog, { poll: text && parsePoll(text), onSubmit() {}, onClose() {} }));
    const dialog = window.document.querySelector('.vc-dialog').parentElement;
    // What's in a field isn't in its HTML.
    const fields = [dialog.querySelector('#poll-question'), ...dialog.querySelectorAll('textarea')];
    fields.forEach((field, at) => {
      const said = typed?.[at] ?? field.value;
      if (field.tagName === 'INPUT') field.setAttribute('value', said); else field.textContent = said;
    });
    for (const box of dialog.querySelectorAll('input[type=checkbox]')) box.toggleAttribute('checked', box.checked);
    const chosen = dialog.querySelector('select');
    for (const one of chosen.options) one.toggleAttribute('selected', one.value === chosen.value);
    if (typed) dialog.querySelector('button[type=submit]').removeAttribute('disabled');
    return pictured(dialog.outerHTML);
  });
}

/** The timestamps dialog (TimestampDialog), at this moment and in this style. */
export function todaysTimestampDialog(date, time, style) {
  return withToday(async ({ load, h, html, pictured }) => {
    const { default: TimestampDialog } = await load('/src/components/TimestampDialog.jsx');
    const { timestampText, formatTimestamp } = await load('/src/utils/timestamps.js');
    html(h(TimestampDialog, { onInsert() {}, onClose() {} }));
    const dialog = window.document.querySelector('.vc-dialog').parentElement;
    const unix = Math.floor(new Date(`${date}T${time}`).getTime() / 1000);
    dialog.querySelector('input[type=date]').setAttribute('value', date);
    dialog.querySelector('input[type=time]').setAttribute('value', time);
    for (const row of dialog.querySelectorAll('.timestamp-style')) {
      const own = row.querySelector('input').value;
      row.classList.toggle('checked', own === style);
      row.querySelector('input').toggleAttribute('checked', own === style);
      row.querySelector('.timestamp-style-preview').textContent = formatTimestamp(unix, own);
    }
    dialog.querySelector('.timestamp-dialog-code code').textContent = timestampText(unix, style);
    return pictured(dialog.outerHTML);
  });
}

/** Who voted for what (PollVoters), those of the answer `first`: in its dialog. `names`: by their ids. */
export function todaysVoters(text, reactions, names, first) {
  return withToday(async ({ load, h, html, pictured }) => {
    const { default: PollVoters } = await load('/src/components/PollVoters.jsx');
    const { parsePoll, pollWithAnswers, tallyVotes } = await load('/src/utils/pollMarkup.js');
    const { mergeProfiles } = await load('/src/utils/profiles.js');
    mergeProfiles(Object.entries(names).map(([id, username]) => ({ id: Number(id), username })));
    const poll = pollWithAnswers(parsePoll(text), reactions, 2);
    html(h(PollVoters, { poll, voters: tallyVotes(poll, reactions).voters, names, userId: 1, initialOption: first, onClose() {} }));
    return pictured(window.document.querySelector('.vc-dialog').parentElement.outerHTML);
  });
}

/** Today's composer with who's typing over it, for each of these: { forward, reply, trouble, typed, typing }. */
export function todaysComposer(states) {
  return withToday(async ({ load, h, html }) => {
    const { default: Composer } = await load('/src/components/Composer.jsx');
    const { default: TypingIndicator } = await load('/src/components/TypingIndicator.jsx');
    const { setForward } = await load('/src/services/forwardStore.js');
    const { applyTyping, resetTyping } = await load('/src/utils/typing.js');
    const nothing = () => {};
    return states.map(({ forward, reply, trouble, typed = '', typing }) => {
      resetTyping();
      setForward(2, forward && { content: forward, at: 1 });
      if (typing) applyTyping({ chatId: 2, userId: 2 });
      const shown = html(h('div', { className: 'vc-column' }, h('div', { className: 'dm-message-wrapper' }), h(TypingIndicator, { chatId: 2, names: { 2: 'ben' } }), h(Composer, {
        chatId: 2, chatName: 'ben', isMobile: false, maxPlaintextLength: 5000, s3Endpoint: 'https://s3', inputRef: { current: null }, onCancelReply: nothing, setError: nothing,
        replyTo: reply ? { id: 1, sender_id: 2, sender_username: 'ben' } : null, error: trouble, showEmojiPicker: false, setShowEmojiPicker: nothing, onSend: nothing, onSendPoll: nothing, people: [], focusOnOpen: false,
      })));
      resetTyping();
      // Its box is only there once the page runs: what it shows is put in.
      const line = typed ? `<p>${typed}</p>` : '<p data-placeholder="Message ben..."><br></p>';
      return shown.replace(/(id="dm-input"[^>]*>).*?(<\/div>)/s, (_, start, end) => `${start}${line}${end}`).replace(/class="send-button"/, `class="send-button${typed ? ' ready' : ''}"`);
    });
  });
}

/** What's attached (AttachmentTray), and what's over the window while files are dragged over it. */
export function todaysFiles(drafts, name) {
  return withToday(async ({ load, h, html }) => {
    const { default: AttachmentTray } = await load('/src/components/AttachmentTray.jsx');
    const { default: FileDropOverlay } = await load('/src/components/FileDropOverlay.jsx');
    const { t } = await load('/src/i18n/index.js');
    const nothing = () => {};
    const tray = html(h(AttachmentTray, { drafts, onRemove: nothing, onToggleSpoiler: nothing }));
    html(h(FileDropOverlay, { title: t('media.fileDrop.title', { name }) }));
    return { tray, over: window.document.querySelector('.file-drop-overlay').outerHTML };
  });
}

/** A voice message being recorded (VoiceRecorderBar), for each of useVoiceRecording's states. */
export function todaysRecorder(states) {
  return withToday(async ({ load, h, html }) => {
    const { default: VoiceRecorderBar } = await load('/src/components/VoiceRecorder.jsx');
    const nothing = () => {};
    const voice = { locked: true, seconds: 0, levels: [], take: null, stop: nothing, send: nothing, cancel: nothing };
    return states.map((state) => html(h(VoiceRecorderBar, { voice: { ...voice, ...state } })));
  });
}

// What's offered over the composer (EditorSuggestions) for `kind` and `query`. `people`: who can be mentioned.
export function todaysSuggestions(people, states) {
  return withToday(async ({ load, h, html }) => {
    const { default: EditorSuggestions } = await load('/src/components/EditorSuggestions.jsx');
    const { searchMentions } = await load('/src/utils/mentions.js');
    const { parseTimePhrase, timestampSuggestions } = await load('/src/utils/timePhrase.js');
    const { mergeProfiles } = await load('/src/utils/profiles.js');
    const { buildEmojiIndex } = await load('/src/emoji/emojiIndex.js');
    const index = buildEmojiIndex(JSON.parse(read('node_modules/@emoji-mart/data/sets/15/twitter.json')));
    mergeProfiles(people);
    const items = {
      emoji: (query) => index.search(query.slice(1), 8),
      mention: (query) => [...searchMentions({ people }, query, 9), ...(query && 'time'.startsWith(query) ? [{ kind: 'timeShortcut', name: 'time' }] : [])],
      time: (query) => [...timestampSuggestions(parseTimePhrase(query)), ...(query ? [] : searchMentions({ people }, 'time', 3))],
    };
    return states.map(([kind, query]) => html(h(EditorSuggestions, { s3Endpoint: 'https://s3', suggest: { kind, query, items: items[kind](query), activeIndex: 0, pick() {}, setActiveIndex() {} } })));
  });
}

export function page(theme, shown) {
  const fonts = css('twemoji-font').replaceAll('../fonts/', `file://${root}/client/src/assets/fonts/`)
    + read('node_modules/@fontsource-variable/figtree/index.css').replaceAll('./files/', `file://${root}/node_modules/@fontsource-variable/figtree/files/`);
  const bootstrap = `@layer bootstrap{${read('node_modules/bootstrap/dist/css/bootstrap.min.css').replace(/@charset[^;]*;/, '')}}`;
  const light = ['light', 'slack'];
  return `<!doctype html><html lang="en" data-theme="${theme}" data-bs-theme="${light.includes(theme) ? 'light' : 'dark'}"><style>${bootstrap}</style>
    <style>${read('node_modules/@fortawesome/fontawesome-svg-core/styles.css')}${fonts}${read('node_modules/highlight.js/styles/atom-one-dark.css')}${css('voicaw')}${css('dms')}${css('guilds')}${css('voiceMessages')}${css('video')}${css('hljs-light')}${['christmas', 'halloween'].map(css).join('').replaceAll('../images/halloween-drip.svg', `data:image/svg+xml;base64,${Buffer.from(read('client/src/assets/images/halloween-drip.svg')).toString('base64')}`)}</style><style>body { margin: 0; overflow: hidden; } #at { box-sizing: border-box; height: 900px; padding: 16px; background: var(--vc-bg-subtle); }
    .dm-message-content { margin: 0; }</style><body><div id="at">${shown}</div>`;
}
