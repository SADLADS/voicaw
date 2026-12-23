import './helpers/mockS3.js';
import { describe, it, expect, afterAll } from 'vitest';
import request from 'supertest';
import { registerUser, loginUser } from './helpers/authFlow.js';

const http = require('http');
const WebSocket = require('ws');
const app = require('../index.js');
const { attachWebSocketServer } = require('../sockets.js');
const { PERMISSIONS: P } = require('../permissions.js');
const { toDiscordPermissions } = require('../discord.js');

// List channels' tasks in the bot API and on the gateway (docs/bots.md, List channels' tasks).

let userCount = 0;
async function makeUser(prefix = 'bt-user') {
  const username = `${prefix}-${++userCount}`;
  const { response: regRes } = await registerUser(app, request, username, 'pw-bot-tasks-1');
  const { response: loginRes } = await loginUser(app, request, username, 'pw-bot-tasks-1');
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

// A guild with an owner, a member, a list channel and a bot.
async function setUp(permissions = P.VIEW_CHANNEL | P.SEND_MESSAGES) {
  const owner = await makeUser('bt-owner');
  const member = await makeUser('bt-member');
  const guild = (await api.post(owner, '/guilds', { name: 'Task Bots' })).body;
  const invite = await api.post(owner, `/guilds/${guild.id}/invites`);
  await api.post(member, `/invites/${invite.body.code}`);
  const board = (await api.post(owner, `/guilds/${guild.id}/channels`, { name: 'Roadmap', type: 'list' })).body;
  const created = await api.post(owner, '/applications', { name: 'Tasker' });
  const bot = { id: created.body.id, token: created.body.token };
  await api.post(owner, '/oauth2/authorize', { client_id: String(bot.id), guild_id: guild.id, permissions: toDiscordPermissions(permissions) });
  return { owner, member, guild, board, bot, general: guild.channels[0], everyone: guild.roles.find((r) => r.is_everyone) };
}

describe('list channels in the bot API', () => {
  it('shows them with their own channel type, and keeps messages and channel changes out', async () => {
    const { guild, board, bot, general } = await setUp(P.VIEW_CHANNEL | P.SEND_MESSAGES | P.MANAGE_CHANNELS | P.MANAGE_ROLES);
    const channels = (await discord.get(bot, `/guilds/${guild.id}/channels`)).body;
    expect(channels.find((c) => c.id === String(board.id))).toMatchObject({ type: 1000, name: 'roadmap', guild_id: String(guild.id) });
    expect((await discord.get(bot, `/channels/${board.id}`)).body).toMatchObject({ id: String(board.id), type: 1000 });

    expect((await discord.get(bot, `/channels/${board.id}/messages`)).body.code).toBe(50024);
    expect((await discord.post(bot, `/channels/${board.id}/messages`, { content: 'hi' })).body.code).toBe(50024);
    expect((await discord.patch(bot, `/channels/${board.id}`, { name: 'x' })).body.code).toBe(50024);
    expect((await discord.delete(bot, `/channels/${board.id}`)).body.code).toBe(50024);
    expect((await discord.put(bot, `/channels/${board.id}/permissions/${guild.id}`, { type: 0, allow: '0', deny: '0' })).body.code).toBe(50024);
    // Tasks only on list channels.
    expect((await discord.get(bot, `/channels/${general.id}/tasks`)).body.code).toBe(50024);
  });

  it('adds, edits, completes, moves and deletes tasks that people see in the app', async () => {
    const { owner, member, board, bot } = await setUp();
    const res = await discord.post(bot, `/channels/${board.id}/tasks`, {
      title: '  Ship  it ', description: 'Soon', due_date: '2027-01-31', assignee_ids: [String(member.id)],
    });
    expect(res.status).toBe(201);
    expect(res.body).toMatchObject({
      channel_id: String(board.id), parent_id: null, position: 0, title: 'Ship it', description: 'Soon', due_date: '2027-01-31',
      completed: false, completed_at: null, completed_by: null, creator_id: String(bot.id), assignee_ids: [String(member.id)], comment_count: 0,
    });
    const top = res.body;
    const sub = (await discord.post(bot, `/channels/${board.id}/tasks`, { title: 'Sub', parent_id: top.id })).body;
    expect(sub.parent_id).toBe(top.id);

    const tasks = (await api.get(owner, `/channels/${board.id}/tasks`)).body;
    expect(tasks.map((t) => t.title).sort()).toEqual(['Ship it', 'Sub']);
    expect((await discord.get(bot, `/channels/${board.id}/tasks`)).body.map((t) => t.id).sort()).toEqual([top.id, sub.id].sort());
    expect((await discord.get(bot, `/channels/${board.id}/tasks/${sub.id}`)).body.title).toBe('Sub');

    const done = (await discord.patch(bot, `/channels/${board.id}/tasks/${top.id}`, { completed: true, assignee_ids: [], due_date: null })).body;
    expect(done).toMatchObject({ completed: true, completed_by: String(bot.id), assignee_ids: [], due_date: null });
    expect(done.completed_at).toMatch(/^\d{4}-\d{2}-\d{2}T/);

    const moved = await discord.put(bot, `/channels/${board.id}/tasks/${sub.id}/position`, { parent_id: null, before_id: top.id });
    expect(moved.body).toEqual([
      { id: sub.id, parent_id: null, position: 0 },
      { id: top.id, parent_id: null, position: 1 },
    ]);
    expect((await discord.put(bot, `/channels/${board.id}/tasks/${top.id}/position`, { parent_id: top.id })).status).toBe(400);

    expect((await discord.delete(bot, `/channels/${board.id}/tasks/${top.id}`)).status).toBe(204);
    expect((await api.get(owner, `/channels/${board.id}/tasks`)).body.map((t) => t.id)).toEqual([Number(sub.id)]);
  });

  it("refuses what's invalid, what its permissions don't allow, and other boards' tasks", async () => {
    const { owner, guild, board, bot, everyone } = await setUp();
    expect((await discord.post(bot, `/channels/${board.id}/tasks`, { title: '' })).status).toBe(400);
    expect((await discord.post(bot, `/channels/${board.id}/tasks`, { title: 'x', due_date: '2027-02-30' })).status).toBe(400);
    expect((await discord.post(bot, `/channels/${board.id}/tasks`, { title: 'x', assignee_ids: ['nope'] })).status).toBe(400);
    expect((await discord.post(bot, `/channels/${board.id}/tasks`, { title: 'x', assignee_ids: ['999999999'] })).status).toBe(400);

    const other = (await api.post(owner, `/guilds/${guild.id}/channels`, { name: 'Other', type: 'list' })).body;
    const elsewhere = (await api.post(owner, `/channels/${other.id}/tasks`, { title: 'Elsewhere' })).body;
    expect((await discord.get(bot, `/channels/${board.id}/tasks/${elsewhere.id}`)).status).toBe(404);
    expect((await discord.patch(bot, `/channels/${board.id}/tasks/${elsewhere.id}`, { title: 'Mine' })).status).toBe(404);

    // @everyone denied Edit Tasks on the board: reading still works, changing doesn't.
    await api.put(owner, `/guilds/${guild.id}/channels/${board.id}/overrides/role/${everyone.id}`, { allow: 0, deny: P.EDIT_TASKS });
    const own = (await api.post(owner, `/channels/${board.id}/tasks`, { title: 'Read only' })).body;
    expect((await discord.get(bot, `/channels/${board.id}/tasks`)).status).toBe(200);
    const refused = await discord.post(bot, `/channels/${board.id}/tasks`, { title: 'x' });
    expect(refused.status).toBe(403);
    expect(refused.body.code).toBe(50013);
    expect((await discord.patch(bot, `/channels/${board.id}/tasks/${own.id}`, { completed: true })).status).toBe(403);
    expect((await discord.delete(bot, `/channels/${board.id}/tasks/${own.id}`)).status).toBe(403);

    // Without View Channel the board isn't there.
    await api.put(owner, `/guilds/${guild.id}/channels/${board.id}/overrides/role/${everyone.id}`, { allow: 0, deny: P.VIEW_CHANNEL });
    expect((await discord.get(bot, `/channels/${board.id}/tasks`)).body.code).toBe(10003);
    expect((await discord.get(bot, `/guilds/${guild.id}/channels`)).body.some((c) => c.id === String(board.id))).toBe(false);
  });

  it('comments, edits and deletes its own comments, and others only with Manage Messages', async () => {
    const { owner, board, bot } = await setUp();
    const task = (await api.post(owner, `/channels/${board.id}/tasks`, { title: 'Talk' })).body;
    const res = await discord.post(bot, `/channels/${board.id}/tasks/${task.id}/comments`, { content: ' Looks good ' });
    expect(res.status).toBe(201);
    expect(res.body).toMatchObject({
      task_id: String(task.id), channel_id: String(board.id), content: 'Looks good', edited_timestamp: null,
      author: { id: String(bot.id), bot: true },
    });
    const mine = res.body;
    const theirs = (await api.post(owner, `/tasks/${task.id}/comments`, { content: 'Thanks' })).body;

    const list = (await discord.get(bot, `/channels/${board.id}/tasks/${task.id}/comments`)).body;
    expect(list.map((c) => c.content)).toEqual(['Looks good', 'Thanks']);
    expect(list[1].author.id).toBe(String(owner.id));

    const edited = (await discord.patch(bot, `/channels/${board.id}/tasks/${task.id}/comments/${mine.id}`, { content: 'Great' })).body;
    expect(edited).toMatchObject({ content: 'Great' });
    expect(edited.edited_timestamp).not.toBeNull();
    expect((await discord.patch(bot, `/channels/${board.id}/tasks/${task.id}/comments/${theirs.id}`, { content: 'x' })).status).toBe(403);
    expect((await discord.delete(bot, `/channels/${board.id}/tasks/${task.id}/comments/${theirs.id}`)).status).toBe(403);
    expect((await discord.delete(bot, `/channels/${board.id}/tasks/${task.id}/comments/${mine.id}`)).status).toBe(204);
    expect((await api.get(owner, `/tasks/${task.id}/comments`)).body.map((c) => c.content)).toEqual(['Thanks']);
  });
});

describe('task labels in the bot API', () => {
  it('makes, lists, changes and deletes labels, and applies them to tasks', async () => {
    const { owner, board, bot } = await setUp();
    const made = await discord.post(bot, `/channels/${board.id}/task-labels`, { name: 'Bug', color: 0xe74c3c });
    expect(made.status).toBe(201);
    expect(made.body).toMatchObject({ channel_id: String(board.id), name: 'Bug', color: 0xe74c3c });
    const auto = (await discord.post(bot, `/channels/${board.id}/task-labels`, { name: 'Docs' })).body;
    expect(auto.color).toBe(0x1abc9c);
    expect((await discord.post(bot, `/channels/${board.id}/task-labels`, { name: 'bug' })).status).toBe(400);
    expect((await discord.get(bot, `/channels/${board.id}/task-labels`)).body.map((l) => l.name)).toEqual(['Bug', 'Docs']);
    expect((await api.get(owner, `/channels/${board.id}/task-labels`)).body.map((l) => l.name)).toEqual(['Bug', 'Docs']);

    const task = (await discord.post(bot, `/channels/${board.id}/tasks`, { title: 'Crash', label_ids: [made.body.id] })).body;
    expect(task.label_ids).toEqual([made.body.id]);
    expect((await discord.patch(bot, `/channels/${board.id}/tasks/${task.id}`, { label_ids: [made.body.id, auto.id] })).body.label_ids.sort())
      .toEqual([made.body.id, auto.id].sort());
    expect((await discord.patch(bot, `/channels/${board.id}/tasks/${task.id}`, { label_ids: ['nope'] })).status).toBe(400);

    expect((await discord.patch(bot, `/channels/${board.id}/task-labels/${made.body.id}`, { name: 'Bugs' })).body.name).toBe('Bugs');
    expect((await discord.delete(bot, `/channels/${board.id}/task-labels/${made.body.id}`)).status).toBe(204);
    expect((await discord.get(bot, `/channels/${board.id}/tasks/${task.id}`)).body.label_ids).toEqual([auto.id]);
    expect((await discord.patch(bot, `/channels/${board.id}/task-labels/${made.body.id}`, { name: 'x' })).status).toBe(404);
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

describe('list channels on the gateway', () => {
  it('lists them in GUILD_CREATE and sends task and comment events with the Guilds intent', async () => {
    const { owner, guild, board, bot } = await setUp();
    const gw = await connectGateway();
    await gw.next((p) => p.op === 10);
    gw.send({ op: 2, d: { token: bot.token, intents: 1, properties: { os: 'linux', browser: 'test', device: 'test' } } });
    const created = await gw.next(dispatch('GUILD_CREATE'));
    expect(created.d.channels.find((c) => c.id === String(board.id))).toMatchObject({ type: 1000 });

    const task = (await api.post(owner, `/channels/${board.id}/tasks`, { title: 'Watch me' })).body;
    expect((await gw.next(dispatch('TASK_CREATE'))).d).toMatchObject({ id: String(task.id), guild_id: String(guild.id), title: 'Watch me' });
    await api.patch(owner, `/tasks/${task.id}`, { title: 'Watched', assigneeIds: [Number(bot.id)] });
    expect((await gw.next(dispatch('TASK_UPDATE'))).d).toMatchObject({ id: String(task.id), title: 'Watched', assignee_ids: [String(bot.id)] });

    const second = (await api.post(owner, `/channels/${board.id}/tasks`, { title: 'Second' })).body;
    await api.put(owner, `/tasks/${second.id}/move`, { parentId: null, beforeId: task.id });
    expect((await gw.next(dispatch('TASK_POSITIONS_UPDATE'))).d).toEqual({
      guild_id: String(guild.id), channel_id: String(board.id),
      tasks: [{ id: String(second.id), parent_id: null, position: 0 }, { id: String(task.id), parent_id: null, position: 1 }],
    });

    const comment = (await api.post(owner, `/tasks/${task.id}/comments`, { content: 'Hello' })).body;
    expect((await gw.next(dispatch('TASK_COMMENT_CREATE'))).d).toMatchObject({
      id: String(comment.id), task_id: String(task.id), content: 'Hello', author: { id: String(owner.id) },
    });
    await api.patch(owner, `/task-comments/${comment.id}`, { content: 'Hi' });
    expect((await gw.next(dispatch('TASK_COMMENT_UPDATE'))).d).toMatchObject({ id: String(comment.id), content: 'Hi' });
    await request(app).delete(`/api/task-comments/${comment.id}`).set(authed(owner));
    expect((await gw.next(dispatch('TASK_COMMENT_DELETE'))).d).toEqual({
      id: String(comment.id), task_id: String(task.id), channel_id: String(board.id), guild_id: String(guild.id),
    });
    const label = (await api.post(owner, `/channels/${board.id}/task-labels`, { name: 'Bug' })).body;
    expect((await gw.next(dispatch('TASK_LABEL_CREATE'))).d).toMatchObject({ id: String(label.id), name: 'Bug', guild_id: String(guild.id) });
    await api.patch(owner, `/task-labels/${label.id}`, { color: 0x123456 });
    expect((await gw.next(dispatch('TASK_LABEL_UPDATE'))).d).toMatchObject({ id: String(label.id), color: 0x123456 });
    await request(app).delete(`/api/task-labels/${label.id}`).set(authed(owner));
    expect((await gw.next(dispatch('TASK_LABEL_DELETE'))).d).toEqual({ id: String(label.id), channel_id: String(board.id), guild_id: String(guild.id) });
    await request(app).delete(`/api/tasks/${task.id}`).set(authed(owner));
    expect((await gw.next(dispatch('TASK_DELETE'))).d).toEqual({ guild_id: String(guild.id), channel_id: String(board.id), ids: [String(task.id)] });
    gw.ws.close(1000);
  });
});

describe('list channels in commands', () => {
  it('are a channel option only when its channel_types names them', async () => {
    const { owner, board, general, bot } = await setUp();
    const [any, lists] = (await discord.put(bot, `/applications/${bot.id}/commands`, [
      { name: 'any', description: 'Any channel', options: [{ type: 7, name: 'where', description: 'Where', required: true }] },
      { name: 'lists', description: 'A list', options: [{ type: 7, name: 'where', description: 'Where', required: true, channel_types: [1000] }] },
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
    expect((await use(any, board)).status).toBe(400);
    expect((await use(lists, general)).status).toBe(400);
    expect((await use(lists, board)).body).toEqual({ ok: true });
    const interaction = (await gw.next(dispatch('INTERACTION_CREATE'))).d;
    expect(interaction.data.resolved.channels[String(board.id)]).toMatchObject({ type: 1000, name: 'roadmap' });
    gw.ws.close(1000);
  });
});
