const db = require('./db');
const { sendToUserSockets } = require('./sockets');
const { sendPushToUser, sendToAndroidApps, getUserImageUrl, groupNameForPush } = require('./push');
const voice = require('./voice');
const voiceRegions = require('./voiceRegions');
const { displayNameOf } = require('./profiles');
const { logCall } = require('./callLog');

// DM and group DM voice calls, through LiveKit (room `call-<id>`), end-to-end encrypted: the
// caller makes the call's key and sends it encrypted (`key_envelope`, which this server can't
// open) with the DM conversation key, or for a group with its current epoch key
// (`key_epoch`). Clients give it to LiveKit's E2EE, so LiveKit only forwards ciphertext too.
//
// A 1:1 call rings the other person for RING_MS on every device (websocket `call_incoming`
// and a push), then counts as missed. Answering on one device stops the others ringing
// (`call_update`). Either person hanging up, or leaving LiveKit, ends it for both (`call_end`).
//
// A group call rings every other member; each can join (or decline) while it lasts, also
// after the ringing stops. It goes on until the last person leaves. Its events go to every
// member, so the group shows a call in progress. Only one call per group.
//
// Calls live in memory: an API restart forgets them (the people in one keep talking until
// they hang up). A user is in at most one call, and never in a call and a voice channel at
// once.

const RING_MS = 45 * 1000;
// How long someone may be gone from a call's room before counting as left: LiveKit's client
// rejoins after a bad network change, which reads as leaving and joining again.
const REJOIN_GRACE_MS = 10 * 1000;
const ROOM_PREFIX = 'call-';

// id -> { id, groupId (null: a 1:1 call), callerId, callerName, calleeId,
//         calleeName, keyEnvelope, keyEpoch, state, createdAt, answeredAt, timer,
//         ringing: Set, participants: Set (group calls: who's in), joined: Set (who has been
//         in it, for the chat's call row: see callLog.js) }
const calls = new Map();

const roomName = (callId) => `${ROOM_PREFIX}${callId}`;

function isIn(call, userId) {
  if (!call.groupId) return call.callerId === userId || (call.calleeId === userId && !call.unheard);
  return call.participants.has(userId);
}

function callOf(userId) {
  for (const call of calls.values()) if (isIn(call, userId)) return call;
  return null;
}

function groupCall(groupId) {
  for (const call of calls.values()) if (call.groupId === groupId) return call;
  return null;
}

// A call ringing for `userId` (for a just-opened app), or the one they're in.
function currentCallFor(userId) {
  for (const call of calls.values()) {
    if (isIn(call, userId) || call.ringing.has(userId)) return call;
  }
  return null;
}

// What clients see.
function publicCall(call) {
  return {
    id: call.id,
    group_id: call.groupId,
    caller_id: call.callerId,
    caller_username: call.callerName,
    callee_id: call.calleeId,
    callee_username: call.calleeName,
    key_envelope: call.keyEnvelope,
    key_epoch: call.keyEpoch,
    state: call.state,
    created_at: call.createdAt,
    answered_at: call.answeredAt,
    // The server's clock when this was sent, so a device whose clock is off can turn
    // answered_at into its own time (else a call timer stays at 0:00 or starts ahead).
    server_now: Date.now(),
    // An unheard call (see startCall) looks rung like any other.
    ringing: call.unheard ? [call.calleeId] : [...call.ringing],
    participants: [...call.participants],
  };
}

async function audience(call) {
  if (call.unheard) return [call.callerId];
  if (!call.groupId) return [call.callerId, call.calleeId];
  const rows = await db.all('SELECT user_id FROM group_dm_members WHERE group_id = ?', [call.groupId]);
  return rows.map((r) => r.user_id);
}

async function tellAll(call, payload) {
  for (const userId of await audience(call)) sendToUserSockets(userId, payload);
}

const announce = (call) => tellAll(call, { type: 'call_update', call: publicCall(call) });

async function push(call, userId, body) {
  try {
    await sendPushToUser(userId, {
      type: 'call',
      // A group's name is encrypted: the service worker decrypts it (see push.js).
      ...(call.groupId ? await groupNameForPush(call.groupId, 'Group call') : { title: call.callerName }),
      body: call.groupId && body === 'Incoming voice call' ? `${call.callerName} started a call` : body,
      url: call.groupId ? `/dm/g/${call.groupId}` : `/dm/${call.callerId}`,
      tag: `call-${call.id}`,
      image: await getUserImageUrl(call.callerId),
      // For the Android app, which rings with Answer and Decline buttons while `ringing`.
      callId: call.id,
      ringing: body === 'Incoming voice call',
      timestamp: Math.floor(Date.now() / 1000),
    }, { TTL: Math.ceil(RING_MS / 1000), urgency: 'high' });
  } catch (err) {
    console.error('Call push failed:', err.message);
  }
}

// The call stopped ringing for `userId` without a "Missed call" (answered, declined, or they
// left): their Android app stops ringing, and their open pages and desktop apps take the
// call's notification down (a browser with no page open keeps it: web push must show
// something, so it can't be sent a silent "take it down").
function stopRinging(call, userId) {
  sendToAndroidApps(userId, { type: 'call_stop', callId: call.id }).catch(() => {});
  sendToUserSockets(userId, { type: 'notification_clear', tags: [`call-${call.id}`] });
}

function removeFromRoom(call, userId) {
  voice.serviceFor(call.regionId)?.removeParticipant(roomName(call.id), String(userId))
    .catch((err) => voice.logLiveKitError('removing someone from a call', err));
}

// Ends the call for everyone. `reason`: 'ended' | 'declined' | 'cancelled' | 'missed'.
async function endCall(call, reason) {
  if (calls.get(call.id) !== call) return;
  calls.delete(call.id);
  clearTimeout(call.timer);
  await tellAll(call, { type: 'call_end', id: call.id, reason });
  await logCall(call, reason);
  voice.serviceFor(call.regionId)?.deleteRoom(roomName(call.id))
    .catch((err) => voice.logLiveKitError('closing a call', err));
  // A ringing notification becomes a missed call.
  const missed = call.groupId ? [...call.ringing] : (reason === 'missed' || reason === 'cancelled' ? [call.calleeId] : []);
  for (const userId of missed) await push(call, userId, 'Missed call');
  for (const userId of call.ringing) if (!missed.includes(userId)) stopRinging(call, userId);
}

// `userId` leaves a group call (hanging up, or no longer in the group); the last one out ends
// it.
async function leaveCall(call, userId) {
  const wasRinging = call.ringing.delete(userId);
  if (wasRinging) stopRinging(call, userId);
  if (!call.participants.delete(userId) && !wasRinging) return;
  removeFromRoom(call, userId);
  if (call.participants.size === 0) await endCall(call, 'ended');
  else await announce(call);
}

// Hangs up whatever call `userId` is in (a 1:1 call ends; the caller before an answer
// cancels it; a group call carries on without them).
async function endCallOf(userId, reason = 'ended') {
  const call = callOf(userId);
  if (!call) return;
  if (call.groupId) await leaveCall(call, userId);
  else await endCall(call, call.state === 'ringing' && call.callerId === userId ? 'cancelled' : reason);
}

// Someone left the group (or was removed): out of its call.
async function leaveGroupCall(groupId, userId) {
  const call = userId != null && groupCall(groupId);
  if (call) await leaveCall(call, userId);
}

function newCall(fields) {
  return {
    groupId: null,
    calleeId: null,
    calleeName: null,
    keyEpoch: null,
    createdAt: Date.now(),
    answeredAt: null,
    ringing: new Set(),
    participants: new Set(),
    joined: new Set(),
    // The voice region it's on (voiceRegions.js): the default one when it started.
    regionId: voiceRegions.forCalls()?.id ?? null,
    ...fields,
  };
}

// The caller rings `callee` ({ id, username }). `id` is made by the caller (a UUID: it's bound
// into the encrypted key). Throws { status, message } when it can't.
//
// A callee already in another call isn't rung, but the caller can't tell (security audit L3:
// "is in another call" told anyone who was on a call): their call is `unheard`, looks like
// ringing until RING_MS and ends as missed, the callee only getting the missed call afterwards
// (the chat's call row and a push), as if they hadn't picked up.
async function startCall({ id, caller, callee, keyEnvelope }) {
  if (calls.has(id)) throw Object.assign(new Error('Call already exists'), { status: 409 });
  await endCallOf(caller.id);
  await voice.disconnect(caller.id);
  const unheard = Boolean(callOf(callee.id));

  const call = newCall({
    id,
    callerId: caller.id,
    callerName: await displayNameOf(caller.id, caller.username),
    calleeId: callee.id,
    calleeName: callee.username,
    keyEnvelope,
    state: 'ringing',
    unheard,
  });
  call.timer = setTimeout(() => endCall(call, 'missed'), RING_MS);
  call.timer.unref?.();
  calls.set(id, call);

  if (!unheard) {
    call.ringing.add(callee.id);
    sendToUserSockets(callee.id, { type: 'call_incoming', call: publicCall(call) });
    push(call, callee.id, 'Incoming voice call');
  }
  // The caller's other devices show it too.
  sendToUserSockets(caller.id, { type: 'call_update', call: publicCall(call) });
  return call;
}

// A group call, rung to every member but the caller who isn't in another call. `members` are
// the group's member ids.
async function startGroupCall({ id, group, caller, keyEnvelope, keyEpoch, members }) {
  if (groupCall(group.id)) throw Object.assign(new Error('There is already a call in this group'), { status: 409 });
  if (calls.has(id)) throw Object.assign(new Error('Call already exists'), { status: 409 });
  await endCallOf(caller.id);
  await voice.disconnect(caller.id);

  const call = newCall({
    id,
    groupId: group.id,
    callerId: caller.id,
    callerName: await displayNameOf(caller.id, caller.username),
    keyEnvelope,
    keyEpoch,
    state: 'active',
    answeredAt: Date.now(),
  });
  call.participants.add(caller.id);
  call.joined.add(caller.id);
  // Nobody who blocked the caller is rung (blocks.js); they can still join from the group.
  const blockers = await require('./blocks').blockersAmong(caller.id, members);
  for (const userId of members) if (userId !== caller.id && !callOf(userId) && !blockers.has(userId)) call.ringing.add(userId);
  // After a while, nobody's rung any more (the call goes on).
  call.timer = setTimeout(async () => {
    const missed = [...call.ringing];
    call.ringing.clear();
    if (calls.get(call.id) !== call) return;
    await announce(call);
    for (const userId of missed) await push(call, userId, 'Missed call');
  }, RING_MS);
  call.timer.unref?.();
  calls.set(id, call);

  for (const userId of call.ringing) {
    sendToUserSockets(userId, { type: 'call_incoming', call: publicCall(call) });
    push(call, userId, 'Incoming voice call');
  }
  await announce(call);
  return call;
}

// `userId` answers (1:1) or joins (group).
async function acceptCall(call, userId) {
  await voice.disconnect(userId);
  if (call.groupId) {
    // Out of any other call first.
    const other = callOf(userId);
    if (other && other !== call) await endCallOf(userId);
    if (call.ringing.delete(userId)) stopRinging(call, userId);
    call.participants.add(userId);
    call.joined.add(userId);
  } else {
    clearTimeout(call.timer);
    call.joined.add(call.callerId).add(call.calleeId);
    // Answered on one of the callee's devices: the others stop.
    stopRinging(call, call.calleeId);
    call.ringing.clear();
    call.state = 'active';
    call.answeredAt = Date.now();
  }
  await announce(call);
}

// Declining: a 1:1 call ends; a group call just stops ringing for them.
async function declineCall(call, userId) {
  if (call.groupId) {
    if (call.ringing.delete(userId)) stopRinging(call, userId);
    await announce(call);
  } else {
    await endCall(call, 'declined');
  }
}

// Everyone in a call may talk, show their camera and share their screen (end-to-end encrypted
// like the rest of the call), at most at the admin's stream limit (as in voice channels).
async function tokenFor(call, userId, username) {
  const token = await voice.roomToken({ room: roomName(call.id), regionId: call.regionId, userId, username, canSpeak: true, canStream: true });
  return { ...token, streamLimit: await voice.streamLimit() };
}

// LiveKit webhooks for call rooms (voice.js passes them on): someone gone for good (not back
// within REJOIN_GRACE_MS) ends a 1:1 call, or leaves a group call. Only from the call's own
// region's server.
async function handleWebhookEvent(event, regionId) {
  const call = calls.get(event.room.name.slice(ROOM_PREFIX.length));
  if (!call || (regionId !== undefined && regionId !== call.regionId)) return;
  const userId = Number(event.participant?.identity);
  const gone = async () => {
    if (call.groupId) await leaveCall(call, userId);
    else await endCall(call, call.state === 'ringing' ? 'cancelled' : 'ended');
  };
  if (event.event === 'room_finished') {
    await endCall(call, 'ended');
  } else if (event.event === 'participant_joined' && call.groupId && !call.participants.has(userId)) {
    // Joined through a token from before a rejoin; still a member?
    const member = await db.get('SELECT 1 FROM group_dm_members WHERE group_id = ? AND user_id = ?', [call.groupId, userId]);
    if (member) {
      call.participants.add(userId);
      call.joined.add(userId);
      await announce(call);
    } else {
      removeFromRoom(call, userId);
    }
  } else if (event.event === 'participant_left') {
    const roomService = voice.serviceFor(call.regionId);
    if (!roomService) {
      await gone();
      return;
    }
    const identity = event.participant?.identity;
    setTimeout(async () => {
      try {
        const participants = await roomService.listParticipants(roomName(call.id));
        if (participants.some((p) => p.identity === identity)) return;
      } catch {
        // The room is gone: so is the call.
      }
      await gone();
    }, REJOIN_GRACE_MS).unref?.();
  }
}

// Whose stream `userId` watches in their call ('' for none), as their `watching` attribute in
// its room (see voice.js setWatching). LiveKit knows who downloads which stream anyway, so
// this tells its server nothing new, though the call is end-to-end encrypted. Returns false
// when they're in no call.
function setWatching(userId, watching) {
  const call = callOf(userId);
  if (!call) return false;
  voice.serviceFor(call.regionId)?.updateParticipant(roomName(call.id), String(userId), {
    attributes: { watching },
  }).catch((err) => voice.logLiveKitError('saving who is watching', err));
  return true;
}

async function userById(id) {
  if (!Number.isInteger(id)) return null;
  return db.get('SELECT id, username FROM users WHERE id = ? AND deleted_at IS NULL AND bot = 0 AND pending = 0', [id]);
}

module.exports = {
  RING_MS,
  calls,
  callOf,
  groupCall,
  currentCallFor,
  publicCall,
  startCall,
  startGroupCall,
  acceptCall,
  declineCall,
  endCall,
  endCallOf,
  leaveGroupCall,
  tokenFor,
  handleWebhookEvent,
  setWatching,
  userById,
};
