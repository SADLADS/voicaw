const WebSocket = require('ws');
const db = require('./db');
const { getPreferences } = require('./preferences');
const { isChatTag, isTagRead } = require('./readTags');

// While someone is using their computer, and it can notify them, their phones stay quiet (decided
// 2026-12-31): what would be pushed to a phone is held here instead. Once they've been away from
// the computer for the minutes they chose (the `phonePushMinutes` preference), or it's gone, the
// chats still unread are sent to the phones after all.
//
// "Using": input within that time, as the computer's presence says (sockets.js `lastInput`; the
// desktop app counts input anywhere on the computer, a browser only in Voicaw). "Can notify": the
// desktop app with notifications on, or a browser whose login has a push subscription.
//
// Held in memory only (payloads carry messages): a restart forgets them, and the chats are still
// unread in the app.

// Calls ring everywhere, and a test is a test.
const NEVER_HELD = new Set(['call', 'test']);
// As long as a push service would keep one.
const MAX_HELD_MS = 24 * 60 * 60 * 1000;
// How many checks in a row (sockets.js's sweep, every 15 s) must find no computer in use before
// anything is sent: a reload or a network blip isn't someone leaving.
const AWAY_CHECKS = 2;

// user id (string) -> { items: Map(tag -> { payload, options, appsOnly, at }), lastInput, awayChecks }
const held = new Map();

const isPhone = (subscription) => Boolean(subscription.fcm || subscription.mobile);

function computers(userId) {
  return (require('./sockets').clients.get(String(userId)) ?? [])
    .filter((s) => s.readyState === WebSocket.OPEN && s.presence?.lastInput != null && !s.presence.mobile);
}

// `rows`: the user's subscriptions, [{ sessionId, subscription }].
async function usingComputer(userId, rows) {
  const able = computers(userId).filter((s) => s.presence.desktopNotifications
    || (s.sessionId != null && rows.some((r) => !isPhone(r.subscription) && String(r.sessionId) === String(s.sessionId))));
  if (!able.length) return false;
  const { phonePushMinutes } = await getPreferences(userId);
  const since = Date.now() - phonePushMinutes * 60 * 1000;
  return able.some((s) => s.presence.lastInput > since);
}

// Whether the phones are to be left out of this push (it's then kept for later). The newest per
// tag is enough: a phone shows one notification per tag.
async function holdForPhones(userId, rows, { payload, options, appsOnly }) {
  if (NEVER_HELD.has(payload.type) || !rows.some((r) => isPhone(r.subscription))) return false;
  const key = String(userId);
  const tag = payload.tag ?? payload.type;
  if (!(await usingComputer(userId, rows))) {
    held.get(key)?.items.delete(tag); // this newer one is going now
    return false;
  }
  if (!held.has(key)) held.set(key, { items: new Map(), lastInput: 0, awayChecks: 0 });
  held.get(key).items.set(tag, { payload, options, appsOnly, at: Date.now() });
  return true;
}

// Those notifications are done with (read, or cleared): nothing to send later.
function dropHeld(userId, tags) {
  const entry = held.get(String(userId));
  if (!entry) return;
  for (const tag of tags) entry.items.delete(tag);
  if (!entry.items.size) held.delete(String(userId));
}

// Whether a held push is still worth sending. A chat's: if it's still unread. Anything else (a
// reaction, a friend request, an event) can't be checked: only if it came after they last
// touched the computer, so they can't have seen it there.
async function stillNews(userId, tag, item, lastInput) {
  if (Date.now() - item.at > MAX_HELD_MS) return false;
  return isChatTag(tag) ? !(await isTagRead(userId, tag)) : item.at > lastInput;
}

// Sends what's held for everyone who has left their computer (sockets.js's sweep).
let releasing = false;
async function releaseHeld() {
  if (releasing) return;
  releasing = true;
  try {
    for (const [userId, entry] of held) {
      try {
        await releaseFor(userId, entry);
      } catch (err) {
        console.error('Could not send held notifications:', err.message);
      }
    }
  } finally {
    releasing = false;
  }
}

async function releaseFor(userId, entry) {
  const { subscriptionsOf, deliver } = require('./push');
  const rows = await subscriptionsOf(userId);
  entry.lastInput = Math.max(entry.lastInput, ...computers(userId).map((s) => s.presence.lastInput));
  if (await usingComputer(userId, rows)) {
    entry.awayChecks = 0;
    return;
  }
  entry.awayChecks += 1;
  if (entry.awayChecks < AWAY_CHECKS) return;
  held.delete(userId);
  const phones = rows.filter((r) => isPhone(r.subscription));
  for (const [tag, item] of entry.items) {
    if (!(await stillNews(userId, tag, item, entry.lastInput))) continue;
    await Promise.all(phones.map((row) => deliver(row, item.payload, item.options, item.appsOnly)));
  }
}

module.exports = { isPhone, holdForPhones, dropHeld, releaseHeld };
