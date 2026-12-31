const db = require('./db');
const { PERMISSIONS, has } = require('./permissions');

// Chats' notification tags: `dm-5` (the other person), `group-<uuid>`, `channel-12`, `bot-dm-7`.
const CHAT_TAG = /^(dm|channel|bot-dm)-(\d+)$|^(group)-([\w-]+)$/;

const isChatTag = (tag) => CHAT_TAG.test(tag ?? '');

// Whether `userId` has nothing left unread in the chat tagged `tag` (or can't see it any more).
// False for any other tag (calls, reactions, friend requests), which have their own clearing.
async function isTagRead(userId, tag) {
  const match = CHAT_TAG.exec(tag ?? '');
  if (!match) return false;
  const kind = match[1] ?? match[3];
  // Required here: these routers need much of the server, and this is loaded early.
  if (kind === 'group') return await require('./routes/groupDms').firstUnread(userId, match[4]) == null;
  const id = Number(match[2]);
  if (kind === 'dm') return !(await db.get('SELECT 1 FROM dm_unread WHERE user_id = ? AND from_user_id = ?', [userId, id]));
  if (kind === 'channel') {
    // A channel they can't see (any more) has nothing for them to read.
    const access = await require('./guilds').getChannelAccess(id, userId);
    if (!access || !has(access.permissions, PERMISSIONS.VIEW_CHANNEL)) return true;
    return await require('./routes/guildMessages').firstUnread(userId, id) == null;
  }
  return !(await db.get(
    `SELECT 1 FROM bot_dm_messages m JOIN bot_dms d ON d.id = m.dm_id
     WHERE d.id = ? AND d.user_id = ? AND m.id > d.read_id AND m.sender_id != d.user_id LIMIT 1`,
    [id, userId]
  ));
}

module.exports = { isChatTag, isTagRead };
