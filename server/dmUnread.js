const db = require('./db');

// Unread DMs are a count per pair of people (`dm_unread`), so a message deleted before it was
// read has to come off it: otherwise its badge stays, with nothing behind it.

// `message` (a direct_messages row: id, sender_id, recipient_id) has been deleted. If it was
// one of its recipient's unread messages, there's one fewer; `first_unread_id` moves on to the
// next one, and with none left the row goes. Rows from before `first_unread_id` can't say which
// messages they count, so they're left as they are. Call inside the delete's transaction.
async function unreadDeleted({ id, sender_id: senderId, recipient_id: recipientId }) {
  const pair = [recipientId, senderId];
  const row = await db.get('SELECT count, first_unread_id FROM dm_unread WHERE user_id = ? AND from_user_id = ?', pair);
  if (row?.first_unread_id == null || id < row.first_unread_id) return;
  let first = row.first_unread_id;
  if (id === first) {
    first = (await db.get(
      'SELECT MIN(id) AS id FROM direct_messages WHERE sender_id = ? AND recipient_id = ? AND id > ?',
      [senderId, recipientId, id]
    )).id;
  }
  if (row.count <= 1 || first == null) {
    await db.run('DELETE FROM dm_unread WHERE user_id = ? AND from_user_id = ?', pair);
  } else {
    await db.run('UPDATE dm_unread SET count = count - 1, first_unread_id = ? WHERE user_id = ? AND from_user_id = ?', [first, ...pair]);
  }
}

// Whether `userId` has unread messages from `fromUserId`.
async function hasUnread(userId, fromUserId) {
  return Boolean(await db.get('SELECT 1 FROM dm_unread WHERE user_id = ? AND from_user_id = ?', [userId, fromUserId]));
}

module.exports = { unreadDeleted, hasUnread };
