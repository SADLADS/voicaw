import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { videoMessageDeleted } from '../services/floatingVideo';
import { onNewDm, onDeleteDm, onEditDm, onReactionAdd, onReactionRemove, onDmPin, onDmLinkPreviews, setActiveChat } from '../utils/ws-client';
import { uploadNamesIn } from '../utils/attachmentMarkup';
import {
  fetchMessagesForUser,
  sendMessageToUser,
  markMessagesRead,
  editMessage as saveEditedMessage,
  deleteMessage as deleteMessageOnServer,
  fetchPins,
  setMessagePinned,
  setLinkPreviews,
  fetchEditHistory,
  fetchMessageRanges,
} from '../services/dmService';
import { searchConversation } from '../services/searchIndex';
import { loadChat } from '../services/offlineCopy';
import { isOfflineMode, isUnreachable } from '../utils/offlineMode';
import { useOfflineChat } from './useOfflineChat';
import { useCatchUp } from './useCatchUp';
import { mergeNewestPage } from '../utils/catchUp';
import {
  encryptDmMessage,
  decryptDmText,
  openDmMessage,
  markRepeatedMessages,
  messageMisplaced,
  decryptMessageRow,
  decryptMessagesBatch,
  decryptReaction,
  deriveConversationKey,
  deriveNotesKey,
  dmContext,
  reactionContext,
} from '../services/encryptionService';
import { loadEncryptionKey, loadOwnPublicKeys } from '../services/keyStore';
import { checkContactKeys, acceptContactKeys } from '../services/contactKeys';
import { dmPreviewsContext, openDmPreviews, sealDmPreviews } from '../services/linkPreviewCrypto';
import { previewsFor } from '../services/linkPreviewService';
import { t } from '../i18n';
import { codedError } from '../utils/errors';
import { useReadInFront } from './useInFront';

// Older history is fetched in pages this size as you scroll up.
export const PAGE_SIZE = 50;

// A decrypted row with its link previews opened (`link_embeds`, drawn as a guild's are; see
// services/linkPreviewCrypto.js), when its sender's app made some.
async function withLinkPreviews(row, key) {
  if (!row.link_previews || row.plaintext == null) return row;
  const context = dmPreviewsContext(row.id, row.sender_id, row.recipient_id);
  return { ...row, link_embeds: await openDmPreviews(row.link_previews, row.content, row.plaintext, key, context) };
}

const decryptRows = async (rows, key) => Promise.all((await decryptMessagesBatch(rows, key)).map((row) => withLinkPreviews(row, key)));

// One DM conversation (with `chatUser`): checks their keys, loads and pages the history,
// sends, edits and deletes, and applies live changes from the websocket. `onRead` runs after
// the conversation is marked read (to refresh unread badges).
//
// Messages are the server's rows plus `plaintext`, `parent_plaintext` and decrypted
// `reactions` ([{ id, user_id, emoji }]); `pinned_at` / `pinned_by` when it's pinned
// (`loadPins`, `setPinned`, `pinsVersion`: bumped on every pin change here). A message being sent has a temporary id and
// `status: 'pending'` (then 'sent', or taken out if it fails); `clientKey` keeps its list key stable once
// the real id arrives. `firstUnread` ({ id }, or null) is the oldest message that was unread
// when the chat opened (from marking it read), where the "New" divider goes (useNewDivider).
//
// `notes`: your notes, a DM to yourself (`chatUser` is you). Encrypted with a key only your
// own key pair derives (deriveNotesKey), from this device's copy of your public key; never
// unread.
//
// Without the server (offline mode, or it can't be reached when the chat opens), the chat comes
// from the offline copy (services/offlineCopy.js, useOfflineChat keeps it): `offlineCopy` is
// then true and the chat is read-only.
export function useConversation({ id, user, chatUser, onRead, notes = false }) {
  const [messages, setMessages] = useState([]);
  const [hasMore, setHasMore] = useState(true);
  const [isLoading, setIsLoading] = useState(true);
  const [error, setError] = useState(null);
  // Bumped by retry() (an error state's Try again): loads it again.
  const [attempt, setAttempt] = useState(0);
  const [sharedKey, setSharedKey] = useState(null);
  // Result of checking the contact's keys (see contactKeys): null while unknown, then
  // 'trusted' | 'verified' | 'changed' | 'invalid'.
  const [keyStatus, setKeyStatus] = useState(null);
  // Bumped to re-run the conversation load (e.g. after accepting a changed key).
  const [keyCheck, setKeyCheck] = useState(0);
  // Bumped whenever a message here is pinned or unpinned (the pins list reloads).
  const [pinsVersion, setPinsVersion] = useState(0);
  const [firstUnread, setFirstUnread] = useState(null);
  // Whose messages `messages` are (the offline copy's key, `chatKey`), and whether they came
  // from the offline copy rather than the server.
  const [loadedFor, setLoadedFor] = useState(null);
  const [fromCopy, setFromCopy] = useState(false);
  const chatKey = id && user?.id ? `${user.id}/${notes ? 'notes' : `dm/${id}`}` : null;

  // Always the current render's messages, for handlers that run later.
  const messagesRef = useRef(messages);
  messagesRef.current = messages;
  const loadingOlder = useRef(false);
  // The conversation currently being shown, so late responses for a previous one are ignored.
  const activeChatId = useRef(id);

  const updateMessage = (messageId, update) => {
    setMessages((prev) => prev.map((m) => (m.id === messageId ? { ...m, ...update(m) } : m)));
  };

  const setMessageReactions = (messageId, update) => {
    updateMessage(messageId, (m) => ({ reactions: update(m.reactions ?? []) }));
  };

  const applyPin = ({ messageId, pinned_at: pinnedAt, pinned_by: pinnedBy }) => {
    updateMessage(messageId, () => ({ pinned_at: pinnedAt, pinned_by: pinnedBy }));
    setPinsVersion((n) => n + 1);
  };

  // `opening`: the read on opening the chat, which says where its unread messages started.
  const readInFront = useReadInFront(chatKey);
  const markRead = (options) => readInFront(sendRead, options);
  const sendRead = async ({ opening }) => {
    try {
      if (!chatUser || notes || isOfflineMode()) return true;
      const chatId = id;
      const first = await markMessagesRead(chatUser.id);
      if (opening && first != null && activeChatId.current === chatId) setFirstUnread({ id: first });
      onRead?.();
      return true;
    } catch (err) {
      console.warn('Failed to mark messages as read', err);
      return false;
    }
  };

  // Tell the server which chat is on screen (no push notifications for it).
  useEffect(() => {
    setActiveChat(id ?? null);
    return () => setActiveChat(null);
  }, [id]);

  // Load a conversation: check the contact's keys, derive the conversation key, then fetch
  // the newest page. This is the only place history is (re)loaded; older pages are only
  // ever prepended by loadMoreMessages.
  useEffect(() => {
    activeChatId.current = id;
    loadingOlder.current = false;
    setMessages([]);
    setHasMore(true);
    setError(null);
    setSharedKey(null);
    setKeyStatus(null);
    setLoadedFor(null);
    setFromCopy(false);

    if (!id || !chatUser || !user?.id) {
      setIsLoading(false);
      return undefined;
    }

    let cancelled = false;
    setIsLoading(true);

    (async () => {
      try {
        // Never use a key straight from the server: only one that's validly signed and
        // matches what this device has seen for this person before.
        let key;
        if (notes) {
          const [myKey, own] = await Promise.all([loadEncryptionKey(), loadOwnPublicKeys()]);
          if (!myKey || !own?.encryptionKey) throw codedError(t('chat.noKeys'), 'no_keys');
          if (cancelled) return;
          setKeyStatus('trusted');
          key = await deriveNotesKey(myKey, own.encryptionKey);
        } else {
          const check = await checkContactKeys(user.id, chatUser);
          if (cancelled) return;
          setKeyStatus(check.status);
          if (!check.encryptionKey) return;

          const myKey = await loadEncryptionKey();
          if (!myKey) throw codedError(t('chat.noKeys'), 'no_keys');
          key = await deriveConversationKey(myKey, check.encryptionKey);
        }

        let page = null;
        try {
          if (!isOfflineMode()) page = await fetchMessagesForUser(id, { limit: PAGE_SIZE });
        } catch (e) {
          if (!isUnreachable(e)) throw e;
        }
        if (!page) {
          const saved = await loadChat(chatKey, { limit: PAGE_SIZE });
          if (cancelled) return;
          if (!saved) throw codedError(t('app.offline.notSaved'), 'offline_not_saved');
          setSharedKey(key);
          setMessages(saved.messages);
          setHasMore(saved.hasMore);
          setFromCopy(true);
          setLoadedFor(chatKey);
          return;
        }
        const decrypted = await decryptRows(page, key);
        if (cancelled) return;

        setSharedKey(key);
        setMessages(decrypted);
        setHasMore(page.length > 0);
        setLoadedFor(chatKey);
      } catch (e) {
        if (cancelled) return;
        console.error('Failed to load chat data:', e);
        setError(e);
      } finally {
        if (!cancelled) setIsLoading(false);
      }
    })();

    return () => {
      cancelled = true;
    };
    // Keyed on the contact's keys rather than the chatUser object, which Layout replaces on
    // every user-list fetch; reloading then would reset the conversation (and scroll).
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id, user?.id, chatUser?.identity_key, chatUser?.encryption_key, chatUser?.encryption_key_signature, keyCheck, notes, attempt]);

  const acceptChangedKey = async () => {
    await acceptContactKeys(user.id, chatUser);
    setKeyCheck((n) => n + 1);
  };

  useEffect(() => {
    setFirstUnread(null);
    if (chatUser?.id) markRead({ opening: true });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [chatUser?.id]);

  const loadMoreMessages = async () => {
    // The list can ask again (every scroll event near the top) before this page arrives.
    if (loadingOlder.current || !sharedKey) return;
    const oldest = messagesRef.current[0];
    if (!oldest) return;

    loadingOlder.current = true;
    const chatId = id;
    try {
      if (fromCopy) {
        const saved = await loadChat(chatKey, { before: oldest.id, limit: PAGE_SIZE });
        if (activeChatId.current !== chatId) return;
        if (saved?.messages.length) setMessages((prev) => [...saved.messages, ...prev]);
        setHasMore(Boolean(saved?.hasMore));
        return;
      }
      const page = await fetchMessagesForUser(chatId, { before: oldest.id, limit: PAGE_SIZE });
      const decrypted = await decryptRows(page, sharedKey);
      if (activeChatId.current !== chatId) return;

      // Skip anything already shown (e.g. overlapping pages), which would otherwise
      // render twice under the same key.
      const known = new Set(messagesRef.current.map((m) => m.id));
      const fresh = decrypted.filter((m) => !known.has(m.id));
      if (fresh.length > 0) setMessages((prev) => markRepeatedMessages([...fresh, ...prev]));
      setHasMore(page.length > 0);
    } catch (e) {
      // Keep the conversation on screen; scrolling back to the top retries.
      console.error('Failed to load older messages:', e);
    } finally {
      if (activeChatId.current === chatId) loadingOlder.current = false;
    }
  };

  // A message from the websocket (already decrypted): ours or theirs in this conversation.
  // Our own echo replaces the matching pending message instead of adding a second copy.
  function addIncomingMessage(message) {
    const chatUserId = String(chatUser.id);
    const myId = String(user.id);
    const sender = String(message.sender_id);
    const recipient = String(message.recipient_id);
    // Checked both ways: in your notes, the chat user is you too.
    const fromChatUser = sender === chatUserId && recipient === myId;
    const fromMeToChatUser = sender === myId && recipient === chatUserId;
    if (!fromChatUser && !fromMeToChatUser) return; // another conversation (Layout badges it)

    setMessages((prev) => {
      if (prev.some((m) => m.id === message.id)) return prev;

      const pendingIndex = prev.findIndex(
        (m) =>
          m.status === 'pending' &&
          m.sender_id === message.sender_id &&
          m.recipient_id === message.recipient_id &&
          m.plaintext === message.plaintext
      );
      if (pendingIndex !== -1) {
        const updated = [...prev];
        updated[pendingIndex] = { ...message, clientKey: prev[pendingIndex].clientKey ?? prev[pendingIndex].id };
        return updated;
      }
      // The same message delivered again (by its header's id) shows a warning.
      return markRepeatedMessages([...prev, message]);
    });
    if (fromChatUser) markRead();
  }

  // Sends `text` (replying to `replyTo`, a message, if given). It shows at once as pending;
  // `resolveText` (async) can turn it into the final text first, e.g. by uploading the
  // attachments it references, whose local copies `localAttachments` shows meanwhile.
  // Resolves to the saved message; throws if sending failed (the pending message is taken out:
  // ChatPane keeps it as unsent, see useUnsentMessages). `nonce` is the same on every retry, so
  // the server saves it once.
  async function sendMessage({ text, replyTo = null, localAttachments = {}, resolveText, nonce }) {
    const tempId = `temp-${nonce ?? Date.now()}`;
    const tempMessage = {
      id: tempId,
      sender_id: user.id,
      recipient_id: chatUser.id,
      plaintext: text,
      status: 'pending',
      timestamp: Math.floor(Date.now() / 1000),
      sender_username: user.username,
      parent_message_id: replyTo?.id ?? null,
      parent_plaintext: replyTo?.plaintext ?? null,
      parent_system: replyTo?.system ?? null,
      localAttachments,
    };
    setMessages((prev) => [...prev, tempMessage]);

    try {
      const finalText = resolveText ? await resolveText() : text;
      if (finalText !== text) {
        // Swap the real text in before sending: our own websocket echo of this message is
        // matched to the pending one by plaintext.
        updateMessage(tempId, () => ({ plaintext: finalText }));
      }

      const encrypted = await encryptDmMessage(finalText, sharedKey, dmContext(user.id, chatUser.id), { replyTo: replyTo?.id ?? null });
      const saved = await sendMessageToUser(chatUser.id, encrypted, replyTo?.id ?? null, uploadNamesIn(finalText), nonce);

      // The websocket echo may already have replaced it, or (a retry of one that did arrive) a
      // reload brought it.
      setMessages((prev) => {
        if (prev.some((m) => m.id === saved.id)) return prev.filter((m) => m.id !== tempId);
        return prev.map((m) => (m.id === tempId ? {
          ...m,
          ...saved,
          clientKey: tempId,
          plaintext: finalText,
          status: 'sent',
          timestamp: saved.timestamp || tempMessage.timestamp,
          parent_plaintext: tempMessage.parent_plaintext,
        } : m));
      });
      setError(null);
      attachLinkPreviews(saved.id, saved.content, finalText);
      return saved;
    } catch (err) {
      console.error('Error sending message:', err);
      setMessages((prev) => prev.filter((m) => m.id !== tempId));
      throw err;
    }
  }

  async function editMessage(messageId, text) {
    // An edit keeps the message's reply, and says which message it edits (see messageMisplaced).
    const replyTo = messagesRef.current.find((m) => m.id === messageId)?.parent_message_id ?? null;
    const encrypted = await encryptDmMessage(text, sharedKey, dmContext(user.id, chatUser.id), { replyTo, editOf: messageId });
    await saveEditedMessage(messageId, encrypted, uploadNamesIn(text));
    // An edit clears the previews (the server too); this device makes them again.
    updateMessage(messageId, () => ({ plaintext: text, content: encrypted, link_embeds: null }));
    attachLinkPreviews(messageId, encrypted, text);
  }

  // Makes and stores the link previews for this device's message (stored as `content`), if it
  // can (services/linkPreviewService.js). Not awaited: the message is already sent, and its
  // previews follow, as a guild's do.
  async function attachLinkPreviews(messageId, content, text) {
    try {
      const embeds = await previewsFor(text);
      if (!embeds.length) return;
      const context = dmPreviewsContext(messageId, user.id, chatUser.id);
      const envelope = await sealDmPreviews(embeds, content, sharedKey, context);
      if (!envelope) return;
      await setLinkPreviews(messageId, envelope);
      const linkEmbeds = await openDmPreviews(envelope, content, text, sharedKey, context);
      updateMessage(messageId, (m) => (m.content === content ? { link_embeds: linkEmbeds } : {}));
    } catch (err) {
      console.warn('Could not add link previews', err?.message);
    }
  }

  async function deleteMessage(messageId) {
    await deleteMessageOnServer(messageId);
    videoMessageDeleted('dm', messageId);
    setMessages((prev) => prev.filter((m) => m.id !== messageId));
  }

  // The conversation's pinned messages, decrypted, most recently pinned first.
  async function loadPins() {
    if (!sharedKey) return [];
    return decryptRows(await fetchPins(chatUser.id), sharedKey);
  }

  // A message's earlier versions (EditHistoryDialog), decrypted: { versions: [{ plaintext
  // (null if it can't be read), written_at, edited }], edited_at }.
  async function loadEdits(msg) {
    const { versions, edited_at } = await fetchEditHistory(msg.id);
    const context = dmContext(msg.sender_id, msg.recipient_id);
    const open = (content) => decryptDmText(content, sharedKey, context).catch(() => null);
    return { versions: await Promise.all(versions.map(async (v) => ({ ...v, plaintext: await open(v.content) }))), edited_at };
  }

  async function setPinned(msg, pinned) {
    applyPin(await setMessagePinned(msg.id, pinned));
  }

  // Whatever the websocket missed (the phone asleep, a reconnect): the newest page again.
  const noteEvent = useCatchUp(async () => {
    const chatId = id;
    const key = sharedKey;
    const rows = await decryptRows(await fetchMessagesForUser(chatId, { limit: PAGE_SIZE }), key);
    if (activeChatId.current !== chatId) return;
    const { gap, added } = mergeNewestPage(messagesRef.current, rows, PAGE_SIZE);
    setMessages((prev) => markRepeatedMessages(mergeNewestPage(prev, rows, PAGE_SIZE).messages));
    if (gap) setHasMore(true);
    if (added.some((m) => String(m.sender_id) === String(chatUser.id) && !notes)) markRead();
  }, Boolean(sharedKey) && loadedFor === chatKey && !fromCopy);

  useOfflineChat({
    chat: chatKey,
    messages,
    hasMore,
    live: loadedFor === chatKey && !fromCopy,
    fetchRanges: (ranges) => fetchMessageRanges(id, ranges),
  });

  // Searches the conversation on this device (services/searchIndex.js): `params` from the
  // search box (utils/searchQuery.js), `options` searchConversation's. -> { total, messages }.
  // Offline, only what the search copy already holds (it can't be brought up to date).
  function searchMessages(params, options) {
    const key = sharedKey;
    const otherId = id;
    return searchConversation({
      key: chatKey,
      fetchPage: (before, limit) => fetchMessagesForUser(otherId, before == null ? { limit } : { before, limit }),
      // Only the text: no replies, reactions or previews. Calls and poll ends have none.
      toEntries: async (rows) => (await Promise.all(rows.filter((r) => !r.system).map(async (r) => {
        try {
          return { i: r.id, s: r.sender_id, t: r.timestamp, p: await decryptDmText(r.content, key, dmContext(r.sender_id, r.recipient_id)) };
        } catch {
          return null;
        }
      }))).filter(Boolean),
      fetchRanges: (ranges) => fetchMessageRanges(otherId, ranges),
    }, params, fromCopy ? { ...options, sync: false } : options);
  }

  // Changes while the chat is still loading, before the listeners below can decrypt them
  // (useCatchUp). Only a new message says whose chat it's in.
  useEffect(() => {
    if (!id) return undefined;
    const stops = [
      onNewDm((message) => {
        if ([message.sender_id, message.recipient_id].map(String).includes(String(id))) noteEvent();
      }),
      ...[onDeleteDm, onEditDm, onReactionAdd, onReactionRemove, onDmPin, onDmLinkPreviews].map((listen) => listen(noteEvent)),
    ];
    return () => stops.forEach((stop) => stop());
  }, [id, noteEvent]);

  // Live changes from the websocket. (A layout effect, as useCatchUp's: nothing falls between
  // the two.)
  useLayoutEffect(() => {
    if (!user?.id || !chatUser?.id || !sharedKey) return undefined;

    const unsubscribeNew = onNewDm(async (message) => {
      addIncomingMessage(await withLinkPreviews(await decryptMessageRow({ ...message, reactions: [] }, sharedKey), sharedKey));
    });

    const unsubscribeDelete = onDeleteDm(({ messageId }) => {
      setMessages((prev) => prev.filter((m) => m.id !== messageId));
    });

    const unsubscribeEdit = onEditDm(async ({ messageId, content }) => {
      const original = messagesRef.current.find((m) => m.id === messageId);
      if (!original) return;
      try {
        const { text: plaintext, sent } = await openDmMessage(content, sharedKey, dmContext(original.sender_id, original.recipient_id));
        const misplaced = messageMisplaced(sent, { ...original, edited: 1 }, { now: Math.floor(Date.now() / 1000) });
        updateMessage(messageId, () => ({ plaintext, content, edited: 1, link_embeds: null, misplaced, sent_id: sent?.id ?? null }));
      } catch (err) {
        console.error('Failed to decrypt edited message', err);
      }
    });

    const unsubscribeReactionAdd = onReactionAdd(async (reaction) => {
      const msg = messagesRef.current.find((m) => m.id === reaction.message_id);
      if (!msg) return; // another conversation, or a message not loaded here
      try {
        const emoji = await decryptReaction(
          reaction.content, sharedKey, reactionContext(msg.id, reaction.user_id, msg.sender_id, msg.recipient_id)
        );
        setMessageReactions(msg.id, (list) =>
          list.some((r) => r.id === reaction.id) ? list : [...list, { id: reaction.id, user_id: reaction.user_id, emoji, timestamp: reaction.timestamp }]
        );
      } catch (err) {
        console.warn('Failed to decrypt reaction', reaction.id, err);
      }
    });

    const unsubscribeReactionRemove = onReactionRemove(({ reactionId, messageId }) => {
      setMessageReactions(messageId, (list) => list.filter((r) => r.id !== reactionId));
    });

    const unsubscribePin = onDmPin((event) => {
      const between = [event.sender_id, event.recipient_id].map(String).sort().join();
      if (between === [user.id, chatUser.id].map(String).sort().join()) applyPin(event);
    });

    const unsubscribeLinkPreviews = onDmLinkPreviews(async ({ messageId, link_previews: previews }) => {
      const msg = messagesRef.current.find((m) => m.id === messageId);
      if (!msg) return;
      const linkEmbeds = await openDmPreviews(previews, msg.content, msg.plaintext, sharedKey, dmPreviewsContext(msg.id, msg.sender_id, msg.recipient_id));
      updateMessage(messageId, (m) => (m.content === msg.content ? { link_embeds: linkEmbeds } : {}));
    });

    return () => {
      unsubscribeNew();
      unsubscribeLinkPreviews();
      unsubscribeDelete();
      unsubscribeEdit();
      unsubscribeReactionAdd();
      unsubscribeReactionRemove();
      unsubscribePin();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [chatUser?.id, user?.id, sharedKey]);

  return {
    messages,
    messagesRef,
    hasMore,
    isLoading,
    error,
    retry: () => setAttempt((n) => n + 1),
    sharedKey,
    keyStatus,
    setKeyStatus,
    acceptChangedKey,
    loadMoreMessages,
    sendMessage,
    editMessage,
    deleteMessage,
    setMessageReactions,
    pinsVersion,
    loadPins,
    setPinned,
    loadEdits,
    firstUnread,
    searchMessages,
    offlineCopy: fromCopy,
  };
}
