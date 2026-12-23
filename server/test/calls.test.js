import './helpers/mockS3.js';
import { sentPushes, waitForPushes } from './helpers/mockWebPush.js';
import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest';
import request from 'supertest';
import { createHash, randomUUID } from 'crypto';
import jwt from 'jsonwebtoken';
import { AccessToken } from 'livekit-server-sdk';
import { registerUser, loginUser } from './helpers/authFlow.js';

const app = require('../index.js');
const voice = require('../voice.js');
const calls = require('../calls.js');
const clients = app.locals.clients;

// LiveKit itself isn't there: this records what the API asks of it.
const liveKitCalls = [];
const fakeRoomService = {
  removeParticipant: async (room, identity) => { liveKitCalls.push(['remove', room, identity]); },
  updateParticipant: async (room, identity, options) => { liveKitCalls.push(['update', room, identity, options]); },
  deleteRoom: async (room) => { liveKitCalls.push(['deleteRoom', room]); },
  listParticipants: async () => [],
};

let userCount = 0;
async function makeUser(prefix = 'caller') {
  const username = `${prefix}-${++userCount}`;
  const password = 'pw-calls-123';
  const { response: regRes } = await registerUser(app, request, username, password);
  const { response: loginRes } = await loginUser(app, request, username, password);
  return { id: regRes.body.id, username, token: loginRes.body.token };
}

const authed = (user) => ({ Authorization: `Bearer ${user.token}` });
const api = {
  get: (user, url) => request(app).get(`/api${url}`).set(authed(user)),
  post: (user, url, body = {}) => request(app).post(`/api${url}`).set(authed(user)).send(body),
  put: (user, url, body = {}) => request(app).put(`/api${url}`).set(authed(user)).send(body),
  delete: (user, url) => request(app).delete(`/api${url}`).set(authed(user)),
};

function listen(user) {
  const events = [];
  const ws = { readyState: 1, send: (m) => events.push(JSON.parse(m)) };
  clients.set(String(user.id), [...(clients.get(String(user.id)) || []), ws]);
  return events;
}
const ofType = (events, type) => events.filter((e) => e.type === type);

const ENVELOPE = `v1.${'A'.repeat(100)}`;
const ring = (caller, callee, callId = randomUUID()) =>
  api.post(caller, '/dm-calls', { calleeId: callee.id, callId, keyEnvelope: ENVELOPE });

async function webhook(event, room, user) {
  const body = JSON.stringify({
    event,
    id: `EV_${randomUUID()}`,
    createdAt: String(Math.floor(Date.now() / 1000)),
    room: { name: room },
    participant: user && { sid: `PA_${randomUUID()}`, identity: String(user.id), name: user.username },
  });
  const token = new AccessToken(process.env.LIVEKIT_API_KEY, process.env.LIVEKIT_API_SECRET);
  token.sha256 = createHash('sha256').update(body).digest('base64');
  const res = await request(app).post('/api/livekit/webhook')
    .set('Authorization', await token.toJwt()).set('Content-Type', 'application/webhook+json').send(body);
  expect(res.status).toBe(200);
}

beforeEach(() => {
  liveKitCalls.length = 0;
  voice.livekit.roomService = fakeRoomService;
});

afterEach(async () => {
  vi.useRealTimers();
  for (const call of [...calls.calls.values()]) await calls.endCall(call, 'ended');
});

describe('DM calls', () => {
  it('rings the other person with the encrypted key, and gives the caller a token', async () => {
    const [alice, bob] = [await makeUser(), await makeUser()];
    const bobEvents = listen(bob);
    const aliceEvents = listen(alice);
    const callId = randomUUID();
    const res = await ring(alice, bob, callId);
    expect(res.status).toBe(201);
    expect(res.body.call).toMatchObject({
      id: callId, caller_id: alice.id, caller_username: alice.username, callee_id: bob.id,
      state: 'ringing', key_envelope: ENVELOPE,
    });
    const claims = jwt.verify(res.body.token, process.env.LIVEKIT_API_SECRET);
    expect(claims.sub).toBe(String(alice.id));
    expect(claims.video).toMatchObject({ room: `call-${callId}`, canPublish: true, canPublishSources: ['microphone', 'camera', 'screen_share', 'screen_share_audio'] });
    expect(res.body.streamLimit).toEqual({ resolution: 'source', frameRate: 60 });

    expect(ofType(bobEvents, 'call_incoming')[0].call).toEqual({ ...res.body.call, server_now: expect.any(Number) });
    expect(ofType(aliceEvents, 'call_update')[0].call.id).toBe(callId);
    expect((await api.get(bob, '/dm-calls/current')).body.id).toBe(callId);
    expect((await api.get(alice, '/dm-calls/current')).body.id).toBe(callId);
  });

  it('pushes the ring, and a missed call if nobody answers', async () => {
    const [alice, bob] = [await makeUser(), await makeUser()];
    await request(app).post('/api/save-subscription').set(authed(bob))
      .send({ subscription: { endpoint: `https://push.test/${bob.id}`, keys: { p256dh: 'p', auth: 'a' } } });
    const since = sentPushes.length;
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    const callId = randomUUID();
    await ring(alice, bob, callId);
    vi.useRealTimers();
    const [push] = await waitForPushes(1, since);
    expect(push.payload).toMatchObject({ type: 'call', title: alice.username, body: 'Incoming voice call', url: `/dm/${alice.id}`, tag: `call-${callId}` });

    const bobEvents = listen(bob);
    await calls.endCall(calls.calls.get(callId), 'missed');
    const pushes = await waitForPushes(2, since);
    expect(pushes[1].payload).toMatchObject({ body: 'Missed call', tag: `call-${callId}` });
    expect(ofType(bobEvents, 'call_end')).toEqual([{ type: 'call_end', id: callId, reason: 'missed' }]);
    expect(liveKitCalls).toContainEqual(['deleteRoom', `call-${callId}`]);
  });

  it('stops ringing after a while', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    const [alice, bob] = [await makeUser(), await makeUser()];
    const callId = randomUUID();
    await ring(alice, bob, callId);
    const aliceEvents = listen(alice);
    await vi.advanceTimersByTimeAsync(calls.RING_MS + 10);
    expect(ofType(aliceEvents, 'call_end')[0]).toMatchObject({ id: callId, reason: 'missed' });
    expect(calls.calls.has(callId)).toBe(false);
  });

  it('lets the person called answer, once', async () => {
    const [alice, bob] = [await makeUser(), await makeUser()];
    const callId = (await ring(alice, bob)).body.call.id;
    expect((await api.post(alice, `/dm-calls/${callId}/accept`)).status).toBe(403);
    const aliceEvents = listen(alice);
    const res = await api.post(bob, `/dm-calls/${callId}/accept`);
    expect(res.status).toBe(200);
    expect(res.body.call.state).toBe('active');
    expect(jwt.decode(res.body.token)).toMatchObject({ sub: String(bob.id), video: { room: `call-${callId}` } });
    expect(ofType(aliceEvents, 'call_update')[0].call.state).toBe('active');
    expect((await api.post(bob, `/dm-calls/${callId}/accept`)).status).toBe(409);
  });

  it('declines, hangs up and cancels, telling both', async () => {
    const [alice, bob] = [await makeUser(), await makeUser()];
    const aliceEvents = listen(alice);

    let callId = (await ring(alice, bob)).body.call.id;
    await api.post(bob, `/dm-calls/${callId}/decline`);
    expect(ofType(aliceEvents, 'call_end').at(-1)).toMatchObject({ id: callId, reason: 'declined' });

    callId = (await ring(alice, bob)).body.call.id;
    await api.delete(alice, `/dm-calls/${callId}`);
    expect(ofType(aliceEvents, 'call_end').at(-1)).toMatchObject({ id: callId, reason: 'cancelled' });

    callId = (await ring(alice, bob)).body.call.id;
    await api.post(bob, `/dm-calls/${callId}/accept`);
    await api.delete(bob, `/dm-calls/${callId}`);
    expect(ofType(aliceEvents, 'call_end').at(-1)).toMatchObject({ id: callId, reason: 'ended' });
    expect((await api.get(alice, '/dm-calls/current')).body).toBeNull();
  });

  it("takes the call's notification down on the callee's open pages once it's answered or declined, not when missed", async () => {
    const [alice, bob] = [await makeUser(), await makeUser()];
    const bobEvents = listen(bob);
    const clears = () => ofType(bobEvents, 'notification_clear').map((e) => e.tags);

    let callId = (await ring(alice, bob)).body.call.id;
    await api.post(bob, `/dm-calls/${callId}/accept`);
    expect(clears()).toEqual([[`call-${callId}`]]);
    await calls.endCall(calls.calls.get(callId), 'ended');

    callId = (await ring(alice, bob)).body.call.id;
    await api.post(bob, `/dm-calls/${callId}/decline`);
    expect(clears().at(-1)).toEqual([`call-${callId}`]);

    // A missed call's notification is replaced by the "Missed call" push instead.
    const before = clears().length;
    callId = (await ring(alice, bob)).body.call.id;
    await api.delete(alice, `/dm-calls/${callId}`);
    expect(clears()).toHaveLength(before);
  });

  it("says whose stream you're watching in the call room's attributes", async () => {
    const [alice, bob] = [await makeUser(), await makeUser()];
    const callId = (await ring(alice, bob)).body.call.id;
    await api.post(bob, `/dm-calls/${callId}/accept`);
    liveKitCalls.length = 0;
    expect((await api.put(bob, '/voice/watching', { watching: alice.id })).body).toEqual({ success: true, in_voice: true });
    expect(liveKitCalls).toEqual([['update', `call-${callId}`, String(bob.id), { attributes: { watching: String(alice.id) } }]]);
  });

  it('keeps outsiders out and checks what it is given', async () => {
    const [alice, bob, eve] = [await makeUser(), await makeUser(), await makeUser('eve')];
    const callId = (await ring(alice, bob)).body.call.id;
    expect((await api.post(eve, `/dm-calls/${callId}/accept`)).status).toBe(404);
    expect((await api.delete(eve, `/dm-calls/${callId}`)).status).toBe(404);
    expect((await api.get(eve, '/dm-calls/current')).body).toBeNull();

    expect((await api.post(eve, '/dm-calls', { calleeId: eve.id, callId: randomUUID(), keyEnvelope: ENVELOPE })).status).toBe(404);
    expect((await api.post(eve, '/dm-calls', { calleeId: 999999, callId: randomUUID(), keyEnvelope: ENVELOPE })).status).toBe(404);
    expect((await api.post(eve, '/dm-calls', { calleeId: bob.id, callId: 'x', keyEnvelope: ENVELOPE })).status).toBe(400);
    expect((await api.post(eve, '/dm-calls', { calleeId: bob.id, callId: randomUUID(), keyEnvelope: 'plain key' })).status).toBe(400);
  });

  it("rings someone busy without telling the caller, who later sees a missed call", async () => {
    const [alice, bob, eve] = [await makeUser(), await makeUser(), await makeUser('eve')];
    await request(app).post('/api/save-subscription').set(authed(bob))
      .send({ subscription: { endpoint: `https://push.test/${bob.id}`, keys: { p256dh: 'p', auth: 'a' } } });
    const bobsCall = (await ring(alice, bob)).body.call.id;
    const [bobEvents, eveEvents] = [bob, eve].map(listen);
    const since = sentPushes.length;
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });

    // To Eve it looks like any ring: no "in another call".
    const busy = await api.post(eve, '/dm-calls', { calleeId: bob.id, callId: randomUUID(), keyEnvelope: ENVELOPE });
    expect(busy.status).toBe(201);
    expect(busy.body.call).toMatchObject({ state: 'ringing', callee_id: bob.id, ringing: [bob.id] });
    const eveCall = busy.body.call.id;
    // Bob isn't rung, his call goes on, and he can't pick this one up.
    expect(ofType(bobEvents, 'call_incoming')).toEqual([]);
    expect((await api.get(bob, '/dm-calls/current')).body.id).toBe(bobsCall);
    expect((await api.post(bob, `/dm-calls/${eveCall}/accept`)).status).toBe(404);

    // It rings out as missed: Eve hears "no answer", Bob gets the missed call afterwards.
    await vi.advanceTimersByTimeAsync(calls.RING_MS + 10);
    vi.useRealTimers();
    expect(ofType(eveEvents, 'call_end')).toEqual([{ type: 'call_end', id: eveCall, reason: 'missed' }]);
    expect(ofType(bobEvents, 'call_end')).toEqual([]);
    const pushes = await waitForPushes(1, since);
    expect(pushes.map((p) => p.payload)).toEqual([expect.objectContaining({ body: 'Missed call', tag: `call-${eveCall}` })]);
    expect(calls.calls.has(bobsCall)).toBe(true);
  });

  it('ends when someone leaves the LiveKit room', async () => {
    const [alice, bob] = [await makeUser(), await makeUser()];
    const callId = (await ring(alice, bob)).body.call.id;
    await api.post(bob, `/dm-calls/${callId}/accept`);
    const aliceEvents = listen(alice);
    // Still in the room after the grace period: nothing happens.
    fakeRoomService.listParticipants = async () => [{ identity: String(bob.id) }];
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    await webhook('participant_left', `call-${callId}`, bob);
    await vi.advanceTimersByTimeAsync(11000);
    expect(calls.calls.has(callId)).toBe(true);
    // Gone for good.
    fakeRoomService.listParticipants = async () => [];
    await webhook('participant_left', `call-${callId}`, bob);
    await vi.advanceTimersByTimeAsync(11000);
    expect(ofType(aliceEvents, 'call_end')).toEqual([{ type: 'call_end', id: callId, reason: 'ended' }]);
  });

  it('never has you in a call and a voice channel at once', async () => {
    const [alice, bob] = [await makeUser(), await makeUser()];
    const guild = (await api.post(alice, '/guilds', { name: 'G' })).body;
    const lounge = (await api.post(alice, `/guilds/${guild.id}/channels`, { name: 'Lounge', type: 'voice' })).body;
    await api.post(alice, `/guilds/${guild.id}/channels/${lounge.id}/voice`);
    await webhook('participant_joined', `channel-${lounge.id}`, alice);
    expect(voice.states.has(alice.id)).toBe(true);

    const callId = (await ring(alice, bob)).body.call.id;
    expect(voice.states.has(alice.id)).toBe(false);
    expect(liveKitCalls).toContainEqual(['remove', `channel-${lounge.id}`, String(alice.id)]);

    await api.post(alice, `/guilds/${guild.id}/channels/${lounge.id}/voice`);
    expect(calls.calls.has(callId)).toBe(false);
  });
});

describe('calls in the DM history', () => {
  const callRows = async (user, other) =>
    (await api.get(user, `/dm-messages/${other.id}?limit=100`)).body.filter((m) => m.system === 'call');
  const unreadFrom = async (user, other) =>
    (await api.get(user, '/dm-get-unread')).body.find((u) => u.from_user_id === other.id)?.count ?? 0;

  it('logs a missed call, unread for the person called, sent like a message', async () => {
    const [alice, bob] = [await makeUser(), await makeUser()];
    const bobEvents = listen(bob);
    const callId = (await ring(alice, bob)).body.call.id;
    await calls.endCall(calls.calls.get(callId), 'missed');

    const [row] = await callRows(bob, alice);
    expect(row).toMatchObject({ sender_id: alice.id, recipient_id: bob.id, system: 'call' });
    expect(JSON.parse(row.content)).toEqual({ v: 1, outcome: 'missed', duration: 0, joined: [] });
    expect(ofType(bobEvents, 'new_dm').at(-1).message).toMatchObject({ id: row.id, system: 'call' });
    expect(await unreadFrom(bob, alice)).toBe(1);
    expect(await unreadFrom(alice, bob)).toBe(0);
  });

  it('counts a call the caller hung up before an answer as missed, and logs a declined one', async () => {
    const [alice, bob] = [await makeUser(), await makeUser()];
    let callId = (await ring(alice, bob)).body.call.id;
    await api.delete(alice, `/dm-calls/${callId}`);
    callId = (await ring(alice, bob)).body.call.id;
    await api.post(bob, `/dm-calls/${callId}/decline`);
    const outcomes = (await callRows(alice, bob)).map((m) => JSON.parse(m.content).outcome);
    expect(outcomes).toEqual(['missed', 'declined']);
  });

  it('logs an answered call with its length, not unread', async () => {
    const [alice, bob] = [await makeUser(), await makeUser()];
    const callId = (await ring(alice, bob)).body.call.id;
    await api.post(bob, `/dm-calls/${callId}/accept`);
    calls.calls.get(callId).answeredAt -= 125 * 1000;
    await api.delete(bob, `/dm-calls/${callId}`);

    const [row] = await callRows(alice, bob);
    const content = JSON.parse(row.content);
    expect(content).toMatchObject({ outcome: 'ended', joined: [alice.id, bob.id] });
    expect(content.duration).toBeGreaterThanOrEqual(125);
    expect(content.duration).toBeLessThan(130);
    expect(await unreadFrom(bob, alice)).toBe(0);
  });

  it("can't be edited, deleted, reacted to, pinned or replied to", async () => {
    const [alice, bob] = [await makeUser(), await makeUser()];
    const callId = (await ring(alice, bob)).body.call.id;
    await calls.endCall(calls.calls.get(callId), 'missed');
    const [row] = await callRows(alice, bob);
    expect((await api.put(alice, `/update-message/${row.id}`, { content: 'v1.x' })).status).toBe(403);
    expect((await api.delete(alice, `/messages/${row.id}`)).status).toBe(403);
    expect((await api.post(bob, '/dm-reactions', { messageId: row.id, content: `v1.${'A'.repeat(123)}=` })).status).toBe(403);
    expect((await api.put(bob, `/dm-messages/${row.id}/pin`)).status).toBe(403);
    expect((await api.post(bob, '/dm-send', { recipient_id: alice.id, content: 'v1.reply', replyTo: row.id })).status).toBe(400);
    expect(await callRows(alice, bob)).toHaveLength(1);
  });
});
