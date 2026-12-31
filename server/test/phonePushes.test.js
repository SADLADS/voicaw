import './helpers/mockS3.js';
import { sentPushes } from './helpers/mockWebPush.js';
import { describe, it, expect } from 'vitest';
import request from 'supertest';
import { registerUser, loginUser } from './helpers/authFlow.js';

const app = require('../index.js');
const db = require('../db.js');
const { releaseHeld } = require('../phonePushes.js');
const { sendPushToUser, clearNotifications } = require('../push.js');
const clients = app.locals.clients;

// While someone is using a computer that can notify them, their phone gets nothing; what's
// still unread once they've left goes to it then (phonePushes.js).

const MINUTE = 60 * 1000;
let count = 0;
async function makeUser() {
  const username = `phone-user-${++count}`;
  const { response: regRes } = await registerUser(app, request, username, 'pw-phone-123');
  const { response: loginRes } = await loginUser(app, request, username, 'pw-phone-123');
  return { id: regRes.body.id, token: loginRes.body.token };
}
const call = (user, method, url, body) => request(app)[method](`/api${url}`).set({ Authorization: `Bearer ${user.token}` }).send(body);
const post = (user, url, body) => call(user, 'post', url, body);

async function subscribe(user, mobile) {
  const endpoint = `https://push.test/${mobile ? 'phone' : 'pc'}-${user.id}-${++count}`;
  const res = await post(user, '/save-subscription', { subscription: { endpoint, keys: { p256dh: 'p', auth: 'a' } }, mobile });
  expect(res.status).toBe(200);
  return endpoint;
}

function connect(user, { awayMs = 0, sessionId, ...presence } = {}) {
  const events = [];
  const ws = { readyState: 1, sessionId, send: (m) => events.push(JSON.parse(m)), presence: { at: Date.now(), lastInput: Date.now() - awayMs, ...presence } };
  clients.set(String(user.id), [...(clients.get(String(user.id)) || []), ws]);
  return { ws, events, notifications: () => events.filter((e) => e.type === 'notification') };
}
const leaves = (device, ms) => { device.ws.presence.lastInput = Date.now() - ms; };
const sentTo = (endpoint) => sentPushes.filter((p) => p.endpoint === endpoint).map((p) => p.payload);
const settle = () => new Promise((r) => setTimeout(r, 150));
const sweepTwice = async () => { await releaseHeld(); await releaseHeld(); };
async function dm(from, to, content = 'v1.hi') {
  expect((await post(from, '/dm-send', { recipient_id: to.id, content })).status).toBe(201);
  await settle();
}

async function pair(presence = { desktopNotifications: true }) {
  const alice = await makeUser();
  const bob = await makeUser();
  const phone = await subscribe(bob, true);
  const pc = connect(bob, presence);
  return { alice, bob, phone, pc };
}

describe('phones while a computer is in use', () => {
  it('leaves the phone out, then sends the newest message once they have left it unread', async () => {
    const { alice, bob, phone, pc } = await pair();
    await dm(alice, bob, 'v1.one');
    await dm(alice, bob, 'v1.two');
    expect(pc.notifications()).toHaveLength(2);
    expect(sentTo(phone)).toEqual([]);

    await sweepTwice(); // still there
    leaves(pc, 4 * MINUTE);
    await sweepTwice();
    expect(sentTo(phone)).toEqual([]);

    leaves(pc, 6 * MINUTE);
    await releaseHeld(); // not at the first look: it could be a reload
    expect(sentTo(phone)).toEqual([]);
    await releaseHeld();
    expect(sentTo(phone)).toEqual([expect.objectContaining({ type: 'dm', tag: `dm-${alice.id}`, ciphertext: 'v1.two' })]);
    await sweepTwice(); // once only
    expect(sentTo(phone)).toHaveLength(1);

    await dm(alice, bob, 'v1.three'); // away now: at once
    expect(sentTo(phone)).toHaveLength(2);
  });

  it('sends nothing later for a chat read meanwhile', async () => {
    const { alice, bob, phone, pc } = await pair();
    await dm(alice, bob);
    expect((await post(bob, `/dm-mark-read/${alice.id}`)).status).toBe(200);
    await settle();
    leaves(pc, 10 * MINUTE);
    await sweepTwice();
    expect(sentTo(phone)).toEqual([]);
  });

  it('sends what is held when the computer goes (closed, asleep)', async () => {
    const { alice, bob, phone } = await pair();
    await dm(alice, bob);
    clients.delete(String(bob.id));
    await sweepTwice();
    expect(sentTo(phone)).toHaveLength(1);
  });

  it('follows the minutes chosen', async () => {
    const { alice, bob, phone, pc } = await pair();
    for (const bad of [0, 11, 2.5, '5', null]) expect((await call(bob, 'put', '/preferences', { phonePushMinutes: bad })).status).toBe(400);
    expect((await call(bob, 'put', '/preferences', { phonePushMinutes: 1 })).body.phonePushMinutes).toBe(1);
    leaves(pc, 2 * MINUTE);
    await dm(alice, bob);
    expect(sentTo(phone)).toHaveLength(1);
  });

  it('sends to the phone at once when the computer cannot notify, says nothing of input, or is another phone', async () => {
    for (const presence of [{ desktopNotifications: false }, { desktopNotifications: true, lastInput: null }, { desktopNotifications: true, mobile: true }]) {
      const { alice, bob, phone } = await pair(presence);
      await dm(alice, bob);
      expect(sentTo(phone)).toHaveLength(1);
    }
  });

  it('counts a browser when its own login has a subscription, which still gets its push', async () => {
    const { alice, bob, phone, pc } = await pair({});
    const { session_id: sessionId } = await db.get('SELECT session_id FROM push_subscriptions WHERE endpoint = ?', [phone]);
    pc.ws.sessionId = sessionId;
    await dm(alice, bob); // that login's only subscription is a phone's
    expect(sentTo(phone)).toHaveLength(1);
    const browser = await subscribe(bob, false);
    await dm(alice, bob);
    expect(sentTo(browser)).toHaveLength(1);
    expect(sentTo(phone)).toHaveLength(1);
  });

  it('always rings, and always sends a test', async () => {
    const { bob, phone } = await pair();
    await sendPushToUser(bob.id, { type: 'call', tag: 'call-1' });
    await sendPushToUser(bob.id, { type: 'test', tag: 'test' });
    expect(sentTo(phone).map((p) => p.type)).toEqual(['call', 'test']);
  });

  it('sends other notifications later only if they came after the last input, and not once cleared', async () => {
    const { bob, phone, pc } = await pair();
    await sendPushToUser(bob.id, { type: 'friend_request', tag: 'friend-1' });
    await settle();
    leaves(pc, 0); // seen at the computer
    await sendPushToUser(bob.id, { type: 'friend_request', tag: 'friend-2' });
    await sendPushToUser(bob.id, { type: 'friend_request', tag: 'friend-3' });
    await clearNotifications(bob.id, 'friend-3');
    // Five minutes on, with no input since friend-2 came.
    clients.delete(String(bob.id));
    pc.ws.presence.lastInput -= 1;
    clients.set(String(bob.id), [pc.ws]);
    await releaseHeld();
    clients.delete(String(bob.id));
    await sweepTwice();
    expect(sentTo(phone).map((p) => p.tag)).toEqual(['friend-2']);
  });
});

describe('POST /notifications/read', () => {
  it('knows group chats, whose ids are not numbers', async () => {
    const bob = await makeUser();
    const tag = 'group-3f2b8c1e-9a4d-4c55-8e0f-1b2c3d4e5f60';
    expect((await post(bob, '/notifications/read', { tags: [tag] })).body).toEqual({ read: [tag] });
  });
});
