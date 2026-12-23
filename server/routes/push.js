const crypto = require('crypto');
const net = require('net');
const express = require('express');
const db = require('../db');
const { authenticateJWT } = require('../auth');
const { sendPushToUser, clearNotifications } = require('../push');
const { PERMISSIONS, has } = require('../permissions');
const { createLimiter, limitRequests } = require('../rateLimit');
const { isPublicAddress } = require('../safeFetch');

// Each saved subscription is a request this server makes for every push to that person, to
// whatever address it names (security audit, 2026-11-18): so only so many per account (the
// oldest go), only https addresses, and saving and testing are rate limited.
const MAX_SUBSCRIPTIONS_PER_USER = 20;
const MAX_ENDPOINT_LENGTH = 2048;
const saves = createLimiter({ windowMs: 60 * 60 * 1000, max: 60 });
const tests = createLimiter({ windowMs: 60 * 1000, max: 5 });

// A web push endpoint as browsers make them: an https address on port 443, of a sane length,
// not a private address written out (names are checked when connecting: push.js's agent).
function isWebPushEndpoint(endpoint) {
  if (typeof endpoint !== 'string' || endpoint.length > MAX_ENDPOINT_LENGTH) return false;
  let url;
  try {
    url = new URL(endpoint);
  } catch {
    return false;
  }
  if (url.protocol !== 'https:' || url.port || url.username || url.password) return false;
  const host = url.hostname.replace(/^\[|\]$/g, '');
  return !net.isIP(host) || isPublicAddress(host);
}

// What a device shows to replace its subscription without a login (see /update-subscription):
// made by the device, only its hash kept.
const MIN_SECRET_LENGTH = 16;
const MAX_SECRET_LENGTH = 200;
const validSecret = (secret) => typeof secret === 'string' && secret.length >= MIN_SECRET_LENGTH && secret.length <= MAX_SECRET_LENGTH;
const hashSecret = (secret) => crypto.createHash('sha256').update(secret).digest('hex');

// A browser's subscription, keeping only what web push uses (never an app's `fcm`).
function webPushSubscription(subscription) {
  const { endpoint, expirationTime = null, keys } = subscription ?? {};
  if (!isWebPushEndpoint(endpoint) || subscription.fcm) return null;
  if (typeof keys?.p256dh !== 'string' || typeof keys?.auth !== 'string' || keys.p256dh.length > 200 || keys.auth.length > 200) return null;
  if (expirationTime !== null && typeof expirationTime !== 'number') return null;
  return { endpoint, expirationTime, keys: { p256dh: keys.p256dh, auth: keys.auth } };
}

// Web push subscriptions: one per device (endpoint), belonging to whoever is logged in there.
const router = express.Router();

router.post('/save-subscription', authenticateJWT, limitRequests(saves), async (req, res) => {
  const userId = req.user.id;
  const { subscription, updateSecret } = req.body;
  if (!subscription) return res.status(400).json({ error: 'Missing subscription' });

  let subObj;
  try {
    subObj = typeof subscription === 'string' ? JSON.parse(subscription) : subscription;
  } catch {
    return res.status(400).json({ error: 'Invalid subscription format' });
  }
  const { endpoint } = subObj ?? {};
  if (!endpoint) return res.status(400).json({ error: 'Subscription endpoint missing' });
  // The Android app: its Firebase token, and the key every push to it is encrypted with (fcm.js).
  if (subObj.fcm || endpoint.startsWith('fcm:')) {
    const { token, key, reactionPushes } = subObj.fcm ?? {};
    if (typeof token !== 'string' || !token || token.length > 4096 || endpoint !== `fcm:${token}` ||
        typeof key !== 'string' || Buffer.from(key, 'base64').length !== 32) {
      return res.status(400).json({ error: 'Invalid app subscription' });
    }
    // `reactionPushes`: the app drops reactions it shouldn't show (push.js sendToReactionApps).
    subObj = { endpoint, fcm: { token, key, ...(reactionPushes === true && { reactionPushes }) } };
  } else if (!isWebPushEndpoint(endpoint)) {
    return res.status(400).json({ error: 'Invalid subscription endpoint' });
  }
  // Apps older than the secret send none: their service worker can't swap the subscription,
  // and the app saves a fresh one the next time it opens.
  const secretHash = !subObj.fcm && validSecret(updateSecret) ? hashSecret(updateSecret) : null;

  // A device (endpoint) belongs to whoever is logged in on it now; otherwise it would
  // keep receiving a previous account's notifications.
  await db.transaction(async () => {
    await db.run('DELETE FROM push_subscriptions WHERE endpoint = ? AND user_id != ?', [endpoint, userId]);
    await db.run(
      `INSERT INTO push_subscriptions (user_id, endpoint, subscription, session_id, update_secret) VALUES (?, ?, ?, ?, ?)
       ON CONFLICT(user_id, endpoint) DO UPDATE SET subscription = excluded.subscription, session_id = excluded.session_id,
         update_secret = excluded.update_secret`,
      [userId, endpoint, JSON.stringify(subObj), req.user.sid, secretHash]
    );
    await db.run(
      `DELETE FROM push_subscriptions WHERE user_id = ? AND id NOT IN
         (SELECT id FROM push_subscriptions WHERE user_id = ? ORDER BY id DESC LIMIT ?)`,
      [userId, userId, MAX_SUBSCRIPTIONS_PER_USER]
    );
  });
  res.json({ success: true });
});

// Stop sending this device notifications (logout, or notifications turned off).
router.post('/delete-subscription', authenticateJWT, async (req, res) => {
  const { endpoint } = req.body || {};
  if (!endpoint) return res.status(400).json({ error: 'Missing endpoint' });
  await db.run('DELETE FROM push_subscriptions WHERE user_id = ? AND endpoint = ?', [req.user.id, endpoint]);
  res.json({ success: true });
});

// The push service replaced a subscription (service worker `pushsubscriptionchange`).
// Unauthenticated because the service worker has no JWT: the device proves it's the one that
// saved the old endpoint with the secret it made then (the endpoint alone isn't enough: the
// next person to log in on that browser gets the same one). Only a browser's subscription, on
// the same push service as the old one.
router.post('/update-subscription', async (req, res) => {
  const { oldEndpoint, secret } = req.body || {};
  const subscription = webPushSubscription(req.body?.subscription);
  if (typeof oldEndpoint !== 'string' || !oldEndpoint) return res.status(400).json({ error: 'Missing endpoint' });
  if (!subscription) return res.status(400).json({ error: 'Invalid subscription' });
  let sameService = false;
  try {
    sameService = new URL(oldEndpoint).host === new URL(subscription.endpoint).host;
  } catch { /* not an address */ }
  if (!sameService) return res.status(400).json({ error: 'Invalid subscription endpoint' });
  if (!validSecret(secret)) return res.status(404).json({ error: 'Unknown subscription' });

  const swapped = await db.transaction(async () => {
    const row = await db.get(
      'SELECT id, user_id FROM push_subscriptions WHERE endpoint = ? AND update_secret = ?',
      [oldEndpoint, hashSecret(secret)]
    );
    if (!row) return false;
    // The account may already have the new one saved (UNIQUE(user_id, endpoint)).
    await db.run('DELETE FROM push_subscriptions WHERE user_id = ? AND endpoint = ? AND id != ?', [row.user_id, subscription.endpoint, row.id]);
    await db.run('UPDATE push_subscriptions SET endpoint = ?, subscription = ? WHERE id = ?', [subscription.endpoint, JSON.stringify(subscription), row.id]);
    return true;
  });
  if (!swapped) return res.status(404).json({ error: 'Unknown subscription' });
  res.json({ success: true });
});

// Lets a user check notifications work on their devices.
router.post('/test-push', authenticateJWT, limitRequests(tests), async (req, res) => {
  res.json(await sendPushToUser(req.user.id, {
    type: 'test',
    title: 'Voicaw',
    body: 'Notifications are working.',
    url: '/settings',
    tag: 'test',
  }));
});

// Which of the chat notifications a device still shows are for chats read since (on another
// device while this one couldn't be told: a browser that wasn't open when the clear went out,
// or before the server kept track). `tags`: theirs (`dm-5`, `group-3`, `channel-12`,
// `bot-dm-7`, at most MAX_READ_TAGS); answers { read: [tags to close] }. Anything else (calls,
// reactions, friend requests) has its own clearing and is never in the answer.
const MAX_READ_TAGS = 50;
router.post('/notifications/read', authenticateJWT, async (req, res) => {
  const tags = Array.isArray(req.body?.tags) ? req.body.tags : null;
  if (!tags || tags.length > MAX_READ_TAGS || !tags.every((tag) => typeof tag === 'string' && tag.length <= 40)) {
    return res.status(400).json({ error: 'Invalid tags' });
  }
  // Required here: these routers need much of the server, and this one is loaded early.
  const { firstUnread: firstUnreadInChannel } = require('./guildMessages');
  const { firstUnread: firstUnreadInGroup } = require('./groupDms');
  const { getChannelAccess } = require('../guilds');
  const userId = req.user.id;
  const isRead = async (tag) => {
    const [, kind, id] = /^(dm|group|channel|bot-dm)-(\d+)$/.exec(tag) ?? [];
    if (!kind) return false;
    const n = Number(id);
    if (kind === 'dm') return !(await db.get('SELECT 1 FROM dm_unread WHERE user_id = ? AND from_user_id = ?', [userId, n]));
    if (kind === 'group') return await firstUnreadInGroup(userId, n) == null;
    if (kind === 'channel') {
      // A channel they can't see (any more) has nothing for them to read.
      const access = await getChannelAccess(n, userId);
      if (!access || !has(access.permissions, PERMISSIONS.VIEW_CHANNEL)) return true;
      return await firstUnreadInChannel(userId, n) == null;
    }
    return !(await db.get(
      `SELECT 1 FROM bot_dm_messages m JOIN bot_dms d ON d.id = m.dm_id
       WHERE d.id = ? AND d.user_id = ? AND m.id > d.read_id AND m.sender_id != d.user_id LIMIT 1`,
      [n, userId]
    ));
  };
  const read = [];
  for (const tag of new Set(tags)) {
    if (await isRead(tag)) read.push(tag);
  }
  // One still noted as shown never had its clear (it was read before the server kept track):
  // the user's other devices take it down too.
  for (const tag of read) await clearNotifications(userId, tag);
  res.json({ read });
});

module.exports = router;
