import { objects } from './helpers/mockS3.js';
import { describe, it, expect, afterAll } from 'vitest';
import request from 'supertest';
import { registerUser, loginUser } from './helpers/authFlow.js';

const http = require('http');
const WebSocket = require('ws');
const app = require('../index.js');
const { attachWebSocketServer } = require('../sockets.js');
const { PERMISSIONS: P } = require('../permissions.js');
const { toDiscordPermissions } = require('../discord.js');
const sharp = require('sharp');
const db = require('../db.js');

// Document channels in the bot API and on the gateway (docs/bots.md, Document channels' documents).

let userCount = 0;
async function makeUser(prefix = 'bd-user') {
  const username = `${prefix}-${++userCount}`;
  const { response: regRes } = await registerUser(app, request, username, 'pw-bot-docs-1');
  const { response: loginRes } = await loginUser(app, request, username, 'pw-bot-docs-1');
  return { id: regRes.body.id, username, token: loginRes.body.token };
}
const authed = (user) => ({ Authorization: `Bearer ${user.token}` });
const api = {
  get: (user, url) => request(app).get(`/api${url}`).set(authed(user)),
  post: (user, url, body = {}) => request(app).post(`/api${url}`).set(authed(user)).send(body),
  put: (user, url, body = {}) => request(app).put(`/api${url}`).set(authed(user)).send(body),
  patch: (user, url, body = {}) => request(app).patch(`/api${url}`).set(authed(user)).send(body),
};
const botAuth = (bot) => ({ Authorization: `Bot ${bot.token}` });
const discord = {
  get: (bot, url) => request(app).get(`/api/v10${url}`).set(botAuth(bot)),
  post: (bot, url, body = {}) => request(app).post(`/api/v10${url}`).set(botAuth(bot)).send(body),
  put: (bot, url, body = {}) => request(app).put(`/api/v10${url}`).set(botAuth(bot)).send(body),
  patch: (bot, url, body = {}) => request(app).patch(`/api/v10${url}`).set(botAuth(bot)).send(body),
  delete: (bot, url) => request(app).delete(`/api/v10${url}`).set(botAuth(bot)),
};

const BOT_PERMISSIONS = P.VIEW_CHANNEL | P.SEND_MESSAGES | P.ADD_REACTIONS | P.CREATE_DOCUMENTS;

// A guild with an owner, a member, a document channel and a bot.
async function setUp(permissions = BOT_PERMISSIONS) {
  const owner = await makeUser('bd-owner');
  const member = await makeUser('bd-member');
  const guild = (await api.post(owner, '/guilds', { name: 'Document Bots' })).body;
  const invite = await api.post(owner, `/guilds/${guild.id}/invites`);
  await api.post(member, `/invites/${invite.body.code}`);
  const docs = (await api.post(owner, `/guilds/${guild.id}/channels`, { name: 'Handbook', type: 'doc' })).body;
  const created = await api.post(owner, '/applications', { name: 'Writer' });
  const bot = { id: created.body.id, token: created.body.token };
  await api.post(owner, '/oauth2/authorize', { client_id: String(bot.id), guild_id: guild.id, permissions: toDiscordPermissions(permissions) });
  return { owner, member, guild, docs, bot, general: guild.channels[0], everyone: guild.roles.find((r) => r.is_everyone) };
}

describe('document channels in the bot API', () => {
  it('shows them with their own channel type, and keeps channel changes, typing and threads out', async () => {
    const { guild, docs, bot, general } = await setUp(BOT_PERMISSIONS | P.MANAGE_CHANNELS | P.MANAGE_ROLES);
    const channels = (await discord.get(bot, `/guilds/${guild.id}/channels`)).body;
    expect(channels.find((c) => c.id === String(docs.id))).toMatchObject({ type: 1001, name: 'handbook', guild_id: String(guild.id) });
    expect((await discord.get(bot, `/channels/${docs.id}`)).body).toMatchObject({ id: String(docs.id), type: 1001 });

    expect((await discord.patch(bot, `/channels/${docs.id}`, { name: 'x' })).body.code).toBe(50024);
    expect((await discord.delete(bot, `/channels/${docs.id}`)).body.code).toBe(50024);
    expect((await discord.put(bot, `/channels/${docs.id}/permissions/${guild.id}`, { type: 0, allow: '0', deny: '0' })).body.code).toBe(50024);
    expect((await discord.post(bot, `/channels/${docs.id}/typing`)).body.code).toBe(50024);
    expect((await discord.post(bot, `/channels/${docs.id}/threads`, { name: 'x' })).body.code).toBe(50024);
    // Documents only in document channels.
    expect((await discord.get(bot, `/channels/${general.id}/documents`)).body.code).toBe(50024);
  });

  it('writes, reads, edits and deletes documents that people see in the app', async () => {
    const { owner, docs, bot } = await setUp();
    const res = await discord.post(bot, `/channels/${docs.id}/documents`, { title: '  Release  notes ', content: '# v2\n\n- Faster\n' });
    expect(res.status).toBe(201);
    expect(res.body).toMatchObject({
      channel_id: String(docs.id), title: 'Release notes', content: '# v2\n\n- Faster', cover: null, author_id: String(bot.id),
      updated_by: String(bot.id), version: 1, open_editing: false, reply_count: 0, last_message_id: null, reactions: [],
    });
    const doc = res.body;

    // In the app's feed, and in the bot's (as cards: the start of the content only).
    expect((await api.get(owner, `/channels/${docs.id}/documents`)).body.map((d) => d.title)).toEqual(['Release notes']);
    const [card] = (await discord.get(bot, `/channels/${docs.id}/documents`)).body;
    expect(card).toMatchObject({ id: doc.id, content_start: '# v2\n\n- Faster' });
    expect(card).not.toHaveProperty('content');
    expect((await discord.get(bot, `/channels/${docs.id}/documents/${doc.id}`)).body.content).toBe('# v2\n\n- Faster');

    // Without a version: replaces what's saved. With a stale one: 409 with the newer document.
    const edited = (await discord.patch(bot, `/channels/${docs.id}/documents/${doc.id}`, { content: '# v2.1', open_editing: true })).body;
    expect(edited).toMatchObject({ content: '# v2.1', version: 2, open_editing: true });
    const stale = await discord.patch(bot, `/channels/${docs.id}/documents/${doc.id}`, { title: 'Old', version: 1 });
    expect(stale.status).toBe(409);
    expect(stale.body.document).toMatchObject({ id: doc.id, version: 2, content: '# v2.1' });
    const current = await discord.patch(bot, `/channels/${docs.id}/documents/${doc.id}`, { title: 'Notes', version: 2 });
    expect(current.body).toMatchObject({ title: 'Notes', version: 3 });
    expect((await api.get(owner, `/documents/${doc.id}`)).body).toMatchObject({ title: 'Notes', content: '# v2.1' });

    expect((await discord.delete(bot, `/channels/${docs.id}/documents/${doc.id}`)).status).toBe(204);
    expect((await api.get(owner, `/documents/${doc.id}`)).status).toBe(404);
    expect((await discord.get(bot, `/channels/${docs.id}/documents/${doc.id}`)).body.code).toBe(10000);
  });

  it("follows the channel's permissions and the author's Others can edit", async () => {
    const { owner, guild, docs, bot, everyone } = await setUp();
    expect((await discord.post(bot, `/channels/${docs.id}/documents`, { title: '' })).status).toBe(400);
    expect((await discord.post(bot, `/channels/${docs.id}/documents`, { title: 'x', content: 'y'.repeat(100001) })).status).toBe(400);
    expect((await discord.post(bot, `/channels/${docs.id}/documents`, { title: 'x', cover: 'https://example.com/a.png' })).status).toBe(400);

    // Someone else's document: only once they open it to editing, never deleting it.
    const theirs = (await api.post(owner, `/channels/${docs.id}/documents`, { title: 'Theirs', content: 'Hi' })).body;
    expect((await discord.patch(bot, `/channels/${docs.id}/documents/${theirs.id}`, { content: 'Mine now' })).status).toBe(403);
    await api.patch(owner, `/documents/${theirs.id}`, { version: theirs.version, open_editing: true });
    expect((await discord.patch(bot, `/channels/${docs.id}/documents/${theirs.id}`, { content: 'Ours' })).body.content).toBe('Ours');
    expect((await discord.patch(bot, `/channels/${docs.id}/documents/${theirs.id}`, { open_editing: false })).status).toBe(403);
    expect((await discord.delete(bot, `/channels/${docs.id}/documents/${theirs.id}`)).status).toBe(403);

    // Another channel's document isn't found here.
    const other = (await api.post(owner, `/guilds/${guild.id}/channels`, { name: 'Other', type: 'doc' })).body;
    const elsewhere = (await api.post(owner, `/channels/${other.id}/documents`, { title: 'Elsewhere' })).body;
    expect((await discord.get(bot, `/channels/${docs.id}/documents/${elsewhere.id}`)).body.code).toBe(10000);

    // Without Create Documents (on for @everyone, so denied on the channel): reading only.
    await api.put(owner, `/guilds/${guild.id}/channels/${docs.id}/overrides/role/${everyone.id}`, { allow: 0, deny: P.CREATE_DOCUMENTS });
    expect((await discord.get(bot, `/channels/${docs.id}/documents`)).status).toBe(200);
    const refused = await discord.post(bot, `/channels/${docs.id}/documents`, { title: 'No' });
    expect(refused.status).toBe(403);
    expect(refused.body.code).toBe(50013);
    // Without View Channel, the channel isn't there at all.
    await api.put(owner, `/guilds/${guild.id}/channels/${docs.id}/overrides/role/${everyone.id}`, { allow: 0, deny: P.VIEW_CHANNEL });
    expect((await discord.get(bot, `/channels/${docs.id}/documents`)).body.code).toBe(10003);
  });

  it('uploads images for documents, which a document then keeps', async () => {
    const { owner, guild, docs, bot, everyone } = await setUp();
    const png = await sharp({ create: { width: 4, height: 3, channels: 3, background: '#f00' } }).png().toBuffer();
    const upload = (files) => {
      let req = request(app).post(`/api/v10/channels/${docs.id}/documents/attachments`).set(botAuth(bot));
      for (const [i, [data, filename]] of files.entries()) req = req.attach(`files[${i}]`, data, filename);
      return req;
    };
    // Its type comes from what it holds, not its name.
    const res = await upload([[png, 'chart.bin']]);
    expect(res.status).toBe(201);
    expect(res.body).toHaveLength(1);
    const [image] = res.body;
    expect(image).toMatchObject({ filename: 'chart.bin', content_type: 'image/png', width: 4, height: 3 });
    const key = image.url.split('/uploads/')[1];
    expect(objects.get(`uploads/${key}`).contentType).toBe('image/png');

    const doc = (await discord.post(bot, `/channels/${docs.id}/documents`, {
      title: 'Charts', cover: image.url, content: `Here:\n\n![Chart](${image.url})`,
    })).body;
    expect(doc.cover).toBe(image.url);
    expect((await api.get(owner, `/documents/${doc.id}`)).body.content).toContain(image.url);
    expect(await db.get("SELECT 1 AS linked FROM upload_refs WHERE kind = 'doc' AND owner_id = ? AND key = ?", [Number(doc.id), key])).toEqual({ linked: 1 });

    // Images only, at least one, and only with Create Documents.
    const text = await upload([[Buffer.from('not a picture'), 'note.png']]);
    expect(text.status).toBe(400);
    expect(text.body.code).toBe(50035);
    expect((await request(app).post(`/api/v10/channels/${docs.id}/documents/attachments`).set(botAuth(bot)).send({})).body.code).toBe(50035);
    expect((await request(app).post(`/api/v10/channels/${guild.channels[0].id}/documents/attachments`).set(botAuth(bot)).attach('files[0]', png, 'a.png')).body.code).toBe(50024);
    await api.put(owner, `/guilds/${guild.id}/channels/${docs.id}/overrides/role/${everyone.id}`, { allow: 0, deny: P.CREATE_DOCUMENTS });
    expect((await upload([[png, 'a.png']])).status).toBe(403);
  });

  it('reacts to documents', async () => {
    const { owner, docs, bot } = await setUp();
    const doc = (await api.post(owner, `/channels/${docs.id}/documents`, { title: 'React' })).body;
    const thumbs = encodeURIComponent('👍');
    expect((await discord.put(bot, `/channels/${docs.id}/documents/${doc.id}/reactions/${thumbs}/@me`)).status).toBe(204);
    expect((await discord.put(bot, `/channels/${docs.id}/documents/${doc.id}/reactions/${thumbs}/@me`)).status).toBe(204);
    await api.post(owner, `/documents/${doc.id}/reactions`, { emoji: '👍' });
    expect((await discord.get(bot, `/channels/${docs.id}/documents/${doc.id}`)).body.reactions).toMatchObject([
      { count: 2, me: true, emoji: { id: null, name: '👍' } },
    ]);
    const users = (await discord.get(bot, `/channels/${docs.id}/documents/${doc.id}/reactions/${thumbs}`)).body;
    expect(users.map((u) => u.id).sort()).toEqual([String(bot.id), String(owner.id)].sort());
    expect((await discord.delete(bot, `/channels/${docs.id}/documents/${doc.id}/reactions/${thumbs}/@me`)).status).toBe(204);
    expect((await api.get(owner, `/documents/${doc.id}`)).body.reactions.map((r) => r.user_id)).toEqual([owner.id]);
  });

  it("reads and sends a document's replies through the message routes", async () => {
    const { owner, docs, bot } = await setUp();
    const doc = (await api.post(owner, `/channels/${docs.id}/documents`, { title: 'Discuss' })).body;
    const theirs = (await api.post(owner, `/channels/${docs.id}/messages`, { content: 'Thoughts?', documentId: doc.id })).body;

    // document_id is needed in a document channel, and must be one of its documents.
    expect((await discord.get(bot, `/channels/${docs.id}/messages`)).body.code).toBe(50035);
    expect((await discord.get(bot, `/channels/${docs.id}/messages?document_id=999999`)).body.code).toBe(10000);
    const read = (await discord.get(bot, `/channels/${docs.id}/messages?document_id=${doc.id}`)).body;
    expect(read.map((m) => m.content)).toEqual(['Thoughts?']);
    expect(read[0].document_id).toBe(String(doc.id));

    expect((await discord.post(bot, `/channels/${docs.id}/messages`, { content: 'Where?' })).body.code).toBe(50035);
    const sent = await discord.post(bot, `/channels/${docs.id}/messages`, { content: 'Looks good', document_id: String(doc.id) });
    expect(sent.status).toBe(200);
    expect(sent.body).toMatchObject({ content: 'Looks good', document_id: String(doc.id) });
    // A reply to a reply finds its document by itself (as a library's message.reply() sends it).
    const answer = await discord.post(bot, `/channels/${docs.id}/messages`, { content: 'Agreed', message_reference: { message_id: String(theirs.id) } });
    expect(answer.body).toMatchObject({ document_id: String(doc.id), type: 19, message_reference: { message_id: String(theirs.id) } });

    const replies = (await api.get(owner, `/channels/${docs.id}/messages?document=${doc.id}`)).body;
    expect(replies.map((m) => m.content)).toEqual(['Thoughts?', 'Looks good', 'Agreed']);
    expect((await api.get(owner, `/channels/${docs.id}/documents`)).body[0].reply_count).toBe(3);

    // Edited, reacted to and deleted as any message.
    expect((await discord.patch(bot, `/channels/${docs.id}/messages/${sent.body.id}`, { content: 'Looks great' })).body.content).toBe('Looks great');
    expect((await discord.put(bot, `/channels/${docs.id}/messages/${theirs.id}/reactions/${encodeURIComponent('🎉')}/@me`)).status).toBe(204);
    expect((await discord.delete(bot, `/channels/${docs.id}/messages/${sent.body.id}`)).status).toBe(204);
    expect((await api.get(owner, `/channels/${docs.id}/messages?document=${doc.id}`)).body.map((m) => m.content)).toEqual(['Thoughts?', 'Agreed']);
  });
});

// ---- The gateway ----

const server = http.createServer(app);
attachWebSocketServer(server);
const port = new Promise((resolve) => server.listen(0, '127.0.0.1', () => resolve(server.address().port)));
afterAll(() => new Promise((resolve) => server.close(resolve)));

async function connectGateway() {
  const ws = new WebSocket(`ws://127.0.0.1:${await port}/api/gateway?v=10&encoding=json`);
  const received = [];
  const waiters = [];
  ws.on('message', (data) => {
    const payload = JSON.parse(data.toString());
    received.push(payload);
    for (const w of [...waiters]) if (w.test(payload)) { waiters.splice(waiters.indexOf(w), 1); w.resolve(payload); }
  });
  const next = (test) => {
    const found = received.find(test);
    if (found) return Promise.resolve(found);
    return new Promise((resolve, reject) => {
      waiters.push({ test, resolve });
      setTimeout(() => reject(new Error('Timed out waiting for a gateway payload')), 5000);
    });
  };
  await new Promise((resolve) => ws.on('open', resolve));
  return { ws, received, next, send: (payload) => ws.send(JSON.stringify(payload)) };
}
const dispatch = (t) => (p) => p.op === 0 && p.t === t;

describe('document channels on the gateway', () => {
  it('lists them in GUILD_CREATE and sends document, reaction and reply events', async () => {
    const { owner, guild, docs, bot } = await setUp();
    const gw = await connectGateway();
    await gw.next((p) => p.op === 10);
    // Guilds, Guild Messages, Guild Message Reactions.
    gw.send({ op: 2, d: { token: bot.token, intents: 1 | (1 << 9) | (1 << 10), properties: { os: 'linux', browser: 'test', device: 'test' } } });
    const created = await gw.next(dispatch('GUILD_CREATE'));
    expect(created.d.channels.find((c) => c.id === String(docs.id))).toMatchObject({ type: 1001 });

    const doc = (await api.post(owner, `/channels/${docs.id}/documents`, { title: 'Watch me', content: 'Body' })).body;
    expect((await gw.next(dispatch('DOCUMENT_CREATE'))).d).toMatchObject({
      id: String(doc.id), guild_id: String(guild.id), channel_id: String(docs.id), title: 'Watch me', content: 'Body', author_id: String(owner.id),
    });
    await api.patch(owner, `/documents/${doc.id}`, { version: doc.version, content: 'New body' });
    expect((await gw.next(dispatch('DOCUMENT_UPDATE'))).d).toMatchObject({ id: String(doc.id), content: 'New body', version: 2 });

    const reaction = (await api.post(owner, `/documents/${doc.id}/reactions`, { emoji: '❤️' })).body;
    expect((await gw.next(dispatch('DOCUMENT_REACTION_ADD'))).d).toEqual({
      user_id: String(owner.id), document_id: String(doc.id), channel_id: String(docs.id), guild_id: String(guild.id), emoji: { id: null, name: '❤️' },
    });
    await request(app).delete(`/api/document-reactions/${reaction.id}`).set(authed(owner));
    expect((await gw.next(dispatch('DOCUMENT_REACTION_REMOVE'))).d).toMatchObject({ user_id: String(owner.id), emoji: { name: '❤️' } });

    const reply = (await api.post(owner, `/channels/${docs.id}/messages`, { content: 'A reply', documentId: doc.id })).body;
    expect((await gw.next(dispatch('MESSAGE_CREATE'))).d).toMatchObject({ id: String(reply.id), content: 'A reply', document_id: String(doc.id) });

    await request(app).delete(`/api/documents/${doc.id}`).set(authed(owner));
    expect((await gw.next(dispatch('DOCUMENT_DELETE'))).d).toEqual({
      id: String(doc.id), channel_id: String(docs.id), guild_id: String(guild.id), message_ids: [String(reply.id)],
    });
    gw.ws.close(1000);
  });
});

describe('document channels in commands', () => {
  it('are a channel option only when its channel_types names them', async () => {
    const { owner, docs, general, bot } = await setUp();
    const [any, documents] = (await discord.put(bot, `/applications/${bot.id}/commands`, [
      { name: 'any', description: 'Any channel', options: [{ type: 7, name: 'where', description: 'Where', required: true }] },
      { name: 'docs', description: 'Documents', options: [{ type: 7, name: 'where', description: 'Where', required: true, channel_types: [1001] }] },
    ])).body;
    const gw = await connectGateway();
    gw.ws.on('message', (raw) => {
      const p = JSON.parse(raw.toString());
      if (p.t === 'INTERACTION_CREATE') {
        request(app).post(`/api/v10/interactions/${p.d.id}/${p.d.token}/callback`).send({ type: 4, data: { content: 'ok' } }).then(() => {});
      }
    });
    await gw.next((p) => p.op === 10);
    gw.send({ op: 2, d: { token: bot.token, intents: 1, properties: { os: 'linux', browser: 'test', device: 'test' } } });
    await gw.next(dispatch('READY'));
    const use = (cmd, channel) => api.post(owner, `/channels/${general.id}/command-interactions`, {
      command_id: cmd.id, options: [{ name: 'where', type: 7, value: String(channel.id) }],
    });
    expect((await use(any, docs)).status).toBe(400);
    expect((await use(documents, general)).status).toBe(400);
    expect((await use(documents, docs)).body).toEqual({ ok: true });
    const interaction = (await gw.next(dispatch('INTERACTION_CREATE'))).d;
    expect(interaction.data.resolved.channels[String(docs.id)]).toMatchObject({ type: 1001, name: 'handbook' });
    gw.ws.close(1000);
  });
});
