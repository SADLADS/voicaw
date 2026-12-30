// Today's app with somebody logged in, writing and reading in chats: node chats.mjs <API> <username> <password>. Each line
// it's given is [what, ...], each it answers { ok } or { error }.
import { createHash } from 'node:crypto';
import { createRequire } from 'node:module';
import { createInterface } from 'node:readline';
import { loginUser } from '../../../../server/test/helpers/authFlow.js';
import { load } from '../../../vectors/app.mjs';
import 'fake-indexeddb/auto';

const [api, username, password] = process.argv.slice(2);
const saved = new Map([['server', JSON.stringify({ api: `${api}/api/`, ws: `${api.replace('http', 'ws')}/` })]]);
globalThis.localStorage = {
  getItem: (name) => saved.get(name) ?? null, setItem: (name, value) => saved.set(name, String(value)), removeItem: (name) => saved.delete(name),
};
const request = createRequire(new URL('../../../../server/package.json', import.meta.url))('supertest');
const app = await load([
  'services/encryptionService', 'services/groupCrypto', 'services/keyStore', 'services/contactKeys', 'services/dmService',
  'services/groupService', 'services/groupKeys', 'services/groupSend', 'utils/loginToken', 'utils/api', 'services/attachmentCrypto', 'services/chunkedAttachment',
  'services/linkPreviewCrypto',
]);
const { response, keys } = await loginUser(api, request, username, password);
const me = { id: response.body.id, username };
app.saveLogin({ token: response.body.token });
await app.storeUserKeys(me.id, keys);

const person = async (id) => (await app.fetchUsersList()).find((one) => one.id === id);
const keyWith = async (id) => {
  const mine = await app.loadEncryptionKey();
  if (id === me.id) return app.deriveNotesKey(mine, (await app.loadOwnPublicKeys()).encryptionKey);
  const { encryptionKey } = await app.checkContactKeys(me.id, await person(id));
  return app.deriveConversationKey(mine, encryptionKey);
};
const signed = (group, row) => app.messageSignatureContext({
  groupId: group, epoch: row.epoch, senderId: row.sender_id, replyTo: row.parent_message_id ?? null, editOf: row.edited ? row.id : null,
});

const doings = {
  // Only friends can be put in a group. Both have to ask.
  befriend: async (id) => { await app.default.put(`/friends/${id}`); },
  // ---- a file, from its address in a message
  async file(address) {
    const { fileUrl, posterUrl, key, nonce, type, size, width, height } = app.parseAttachmentUrl(address);
    const get = async (url) => (await fetch(url)).arrayBuffer();
    const file = await app.decryptChunkedAttachment(await get(fileUrl), key, nonce, size);
    const poster = Buffer.from(await app.decryptPoster(await get(posterUrl), key)).toString('base64');
    return { type, size, width, height, sha256: createHash('sha256').update(file).digest('base64'), poster };
  },
  // ---- the words added to the dictionary
  async words(...now) {
    const key = await app.deriveDictionaryKey(await app.loadEncryptionKey(), (await app.loadOwnPublicKeys()).encryptionKey);
    const { data } = await app.default.get('/dictionary');
    if (!now.length) return data.dictionary ? app.decryptDictionary(data.dictionary, key, me.id) : [];
    return (await app.default.put('/dictionary', { dictionary: await app.encryptDictionary(now[0], key, me.id), version: data.version })).data.version;
  },
  // ---- how often each emoji is used
  async emoji(...usage) {
    const key = await app.deriveEmojiUsageKey(await app.loadEncryptionKey(), (await app.loadOwnPublicKeys()).encryptionKey);
    const { data } = await app.default.get('/emoji-usage');
    if (!usage.length) return app.decryptEmojiUsage(data.emojiUsage, key, me.id);
    const [counts, tone, reactions] = usage;
    return (await app.default.put('/emoji-usage', { emojiUsage: await app.encryptEmojiUsage(counts, tone, key, me.id, reactions), version: data.version })).data.version;
  },
  // ---- with somebody, or notes
  read: async (id) => app.decryptMessagesBatch(await app.fetchMessagesForUser(id), await keyWith(id)),
  async previews(id) {
    const [key, rows] = [await keyWith(id), await doings.read(id)];
    return Promise.all(rows.map((row) => row.link_previews && app.openDmPreviews(row.link_previews, row.content, row.plaintext, key, app.dmPreviewsContext(row.id, row.sender_id, row.recipient_id))));
  },
  async write(id, text, replyTo = null) {
    const content = await app.encryptDmMessage(text, await keyWith(id), app.dmContext(me.id, id), { replyTo });
    return (await app.sendMessageToUser(id, content, replyTo)).id;
  },
  async edit(id, message, text) {
    const content = await app.encryptDmMessage(text, await keyWith(id), app.dmContext(me.id, id), { editOf: message });
    await app.editMessage(message, content);
  },
  async react(id, message, by, emoji) {
    const context = app.reactionContext(message, me.id, by, by === me.id ? id : me.id);
    return (await app.addReaction(message, await app.encryptReaction(emoji, await keyWith(id), context))).id;
  },
  delete: (message) => app.deleteMessage(message),
  typing: async (chat) => { await app.default.post('/typing', { chatId: String(chat) }); },
  // ---- groups
  newGroup: async (others, name) => (await app.createGroup(me, await Promise.all(others.map(person)), name)).id,
  add: async (group, id) => { await app.changeMembership(me, group, 'add', await person(id)); },
  remove: async (group, id) => { await app.changeMembership(me, group, 'remove', { id }); },
  leave: async (group) => { await app.changeMembership(me, group, 'leave'); },
  rename: async (group, name) => { await app.renameGroup(me, group, name); },
  setPicture: async (group, bytes) => { await app.setGroupPicture(me, group, bytes && new Uint8Array(bytes)); },
  async look(group) {
    const look = await app.groupProfileOf(me, (await app.fetchGroups()).find((one) => one.id === group));
    if (!look?.picture) return look;
    const data = await app.fetchGroupPicture(group, look.picture.id);
    return { ...look, picture: [...new Uint8Array(await app.decryptGroupPicture(data, look.picture, group))] };
  },
  members: async (group) => [...(await app.openGroup(me, group)).log.members.keys()],
  writeGroup: async (group, text, replyToId = null) => (await app.sendGroupText(me, group, text, { replyToId })).message.id,
  async readGroup(group) {
    const opened = await app.openGroup(me, group);
    return Promise.all((await app.fetchGroupMessages(group)).filter((row) => !row.system).map(async (row) => {
      const key = opened.keys.get(row.epoch);
      const identity = opened.log.identityKeys.get(row.sender_id);
      const message = await app.decryptGroupMessage(row.content, key, app.groupMessageContext(group, row.epoch, row.sender_id), identity, signed(group, row));
      const reactions = await Promise.all(row.reactions.map((one) => app.decryptGroupReaction(
        one.content, key, app.groupReactionContext(group, row.id, one.user_id), opened.log.identityKeys.get(one.user_id),
        app.reactionSignatureContext({ groupId: group, epoch: row.epoch, messageId: row.id, reactorId: one.user_id }),
      )));
      return { id: row.id, text: message.text, verified: message.verified, misplaced: app.messageMisplaced(message.sent, row), reactions };
    }));
  },
  async editGroup(group, message, text) {
    const row = (await app.fetchGroupMessages(group)).find((one) => one.id === message);
    const key = (await app.openGroup(me, group)).keys.get(row.epoch);
    const replyTo = row.parent_message_id ?? null;
    const content = await app.encryptGroupChatMessage(text, key, app.groupMessageContext(group, row.epoch, me.id), await app.loadIdentityKey(),
      signed(group, { ...row, edited: 1 }), { replyTo, editOf: message });
    await app.editGroupMessage(message, content);
  },
  async reactGroup(group, message, emoji) {
    const row = (await app.fetchGroupMessages(group)).find((one) => one.id === message);
    const key = (await app.openGroup(me, group)).keys.get(row.epoch);
    const context = app.reactionSignatureContext({ groupId: group, epoch: row.epoch, messageId: message, reactorId: me.id });
    return (await app.addGroupReaction(message, await app.encryptGroupReaction(emoji, key, app.groupReactionContext(group, message, me.id), await app.loadIdentityKey(), context))).id;
  },
  // ---- calls
  async call(id) {
    const [call, key] = [crypto.randomUUID(), app.generateCallKey()];
    const keyEnvelope = await app.encryptCallKey(key, await keyWith(id), app.callKeyContext(call, me.id, id));
    await app.default.post('/dm-calls', { calleeId: id, callId: call, keyEnvelope });
    return { call, key: [...key] };
  },
  async answer() {
    const { data: call } = await app.default.get('/dm-calls/current');
    const key = await app.decryptCallKey(call.key_envelope, await keyWith(call.caller_id), app.callKeyContext(call.id, call.caller_id, me.id));
    await app.default.post(`/dm-calls/${call.id}/accept`);
    return { call: call.id, key: [...key] };
  },
  async callGroup(group) {
    const [call, key, { epoch, key: epochKey }] = [crypto.randomUUID(), app.generateCallKey(), await app.currentEpoch(me, group)];
    const keyEnvelope = await app.encryptGroupCallKey(key, epochKey, app.groupCallKeyContext(call, group, epoch, me.id), await app.loadIdentityKey(),
      app.callKeySignatureContext({ callId: call, groupId: group, epoch, callerId: me.id }));
    await app.default.post(`/group-dms/${group}/call`, { callId: call, epoch, keyEnvelope });
    return { call, key: [...key] };
  },
  async joinGroupCall(group) {
    const [opened, call] = [await app.openGroup(me, group), (await app.default.get(`/group-dms/${group}`)).data.call];
    const [epoch, callerId] = [call.key_epoch, call.caller_id];
    const key = await app.decryptGroupCallKey(call.key_envelope, opened.keys.get(epoch), app.groupCallKeyContext(call.id, group, epoch, callerId),
      opened.log.identityKeys.get(callerId), app.callKeySignatureContext({ callId: call.id, groupId: group, epoch, callerId }));
    await app.default.post(`/dm-calls/${call.id}/accept`);
    return { call: call.id, key: [...key] };
  },
  current: async () => (await app.default.get('/dm-calls/current')).data?.id,
  decline: async (call) => { await app.default.post(`/dm-calls/${call}/decline`); },
  hangUp: async (call) => { await app.default.delete(`/dm-calls/${call}`); },
};

const say = (answer) => process.stdout.write(`\u0001${JSON.stringify(answer)}\n`);
say({ ok: me.id });
for await (const line of createInterface({ input: process.stdin })) {
  const [what, ...rest] = JSON.parse(line);
  try {
    say({ ok: (await doings[what](...rest)) ?? null });
  } catch (error) {
    say({ error: error.response?.data?.error ?? error.stack });
  }
}
process.exit(0);
