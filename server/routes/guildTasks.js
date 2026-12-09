const express = require('express');
const db = require('../db');
const { authenticateJWT } = require('../auth');
const { PERMISSIONS, has } = require('../permissions');
const { getChannelAccess, getChannelViewers, sendToChannel } = require('../guilds');
const levels = require('../guildLevels');
const { limit } = require('../guildLimits');
const { ActionError, withActionErrors } = require('../actionError');
const {
  MAX_TITLE,
  MAX_DESCRIPTION,
  MAX_COMMENT,
  MAX_COMMENTS_PER_TASK,
  MAX_ASSIGNEES,
  MAX_TASKS_PER_BOARD,
  MAX_DEPTH,
  boardTasks,
  getTask,
  subtreeIds,
  depthOf,
  heightOf,
  deleteTaskRows,
  notifyAssigned,
} = require('../guildTasks');

// List channels: tasks and their comments. A task has no permissions of its own: its board's
// (the channel's) decide. View Channel sees the board (without it, 404), Edit Tasks adds,
// edits, assigns, completes, moves and deletes tasks, Send Messages comments, and Manage
// Messages deletes other people's comments. Events go to whoever can see the board.
const router = express.Router();

const now = () => Math.floor(Date.now() / 1000);
const notFound = (res, what = 'Task') => res.status(404).json({ error: `${what} not found` });

// The board as the caller sees it ({ channel, member, permissions }), or null if it isn't a
// list channel they can see.
async function boardAccess(channelId, userId) {
  const access = await getChannelAccess(channelId, userId);
  if (!access || access.channel.type !== 'list' || !has(access.permissions, PERMISSIONS.VIEW_CHANNEL)) return null;
  return access;
}

// req.access for the board in the URL.
async function requireBoard(req, res, next) {
  const access = await boardAccess(Number(req.params.channelId), req.user.id);
  if (!access) return notFound(res, 'Channel');
  req.access = access;
  next();
}

// req.task and req.access for the task in the URL (404 if the caller can't see its board).
async function requireTask(req, res, next) {
  const task = await getTask(Number(req.params.taskId));
  const access = task && await boardAccess(task.channel_id, req.user.id);
  if (!access) return notFound(res);
  req.task = task;
  req.access = access;
  next();
}

const event = (access, type, fields) => ({ type, guildId: access.channel.guild_id, channelId: access.channel.id, ...fields });

// ---- Checking what's sent ----

function cleanTitle(title) {
  if (typeof title !== 'string') return null;
  const trimmed = title.replace(/\s+/g, ' ').trim();
  return trimmed && trimmed.length <= MAX_TITLE ? trimmed : null;
}

// undefined: not sent; null: cleared; false: invalid.
function cleanDescription(description) {
  if (description === undefined) return undefined;
  if (description === null) return null;
  if (typeof description !== 'string' || description.length > MAX_DESCRIPTION) return false;
  return description.trim() ? description.replace(/\s+$/, '') : null;
}

// 'YYYY-MM-DD' (a real day), null to clear; false if invalid.
function cleanDueDate(date) {
  if (date === undefined) return undefined;
  if (date === null || date === '') return null;
  if (typeof date !== 'string' || !/^\d{4}-\d{2}-\d{2}$/.test(date)) return false;
  const parsed = new Date(`${date}T00:00:00Z`);
  return !Number.isNaN(parsed.getTime()) && parsed.toISOString().slice(0, 10) === date ? date : false;
}

// The assignees as a list of distinct user ids who can see the board; false if invalid.
async function cleanAssignees(ids, channel) {
  if (ids === undefined) return undefined;
  if (!Array.isArray(ids) || ids.some((id) => !Number.isInteger(id))) return false;
  const unique = [...new Set(ids)];
  if (unique.length > MAX_ASSIGNEES) return false;
  if (!unique.length) return unique;
  const viewers = new Set(await getChannelViewers(channel));
  return unique.every((id) => viewers.has(id)) ? unique : false;
}

// Sets the task's assignees to `userIds`; resolves to those newly added.
async function setAssignees(taskId, userIds, actorId) {
  const current = (await db.all('SELECT user_id FROM guild_task_assignees WHERE task_id = ?', [taskId])).map((r) => r.user_id);
  const added = userIds.filter((id) => !current.includes(id));
  const removed = current.filter((id) => !userIds.includes(id));
  for (const id of removed) await db.run('DELETE FROM guild_task_assignees WHERE task_id = ? AND user_id = ?', [taskId, id]);
  const at = now();
  for (const id of added) {
    await db.run(
      'INSERT INTO guild_task_assignees (task_id, user_id, assigned_by, assigned_at) VALUES (?, ?, ?, ?)',
      [taskId, id, actorId, at]
    );
  }
  return added;
}

// `parentId` must be a task on the same board (or null: the top level).
async function checkParent(parentId, channelId) {
  if (parentId == null) return true;
  if (!Number.isInteger(parentId)) return false;
  return Boolean(await db.get('SELECT id FROM guild_tasks WHERE id = ? AND channel_id = ?', [parentId, channelId]));
}

// Puts `taskId` among `parentId`'s children just before `beforeId` (null: at the end) and
// numbers them again. Resolves to the siblings' new { id, parent_id, position }.
async function placeTask(channelId, taskId, parentId, beforeId) {
  const siblings = (await db.all(
    `SELECT id FROM guild_tasks WHERE channel_id = ? AND parent_id IS ? AND id != ? ORDER BY position, id`,
    [channelId, parentId ?? null, taskId]
  )).map((r) => r.id);
  const at = beforeId == null ? siblings.length : siblings.indexOf(beforeId);
  if (at < 0) return null;
  siblings.splice(at, 0, taskId);
  const placed = [];
  for (const [position, id] of siblings.entries()) {
    await db.run('UPDATE guild_tasks SET position = ?, parent_id = ? WHERE id = ?', [position, parentId ?? null, id]);
    placed.push({ id, parent_id: parentId ?? null, position });
  }
  return placed;
}

// ---- Actions ----
// Shared by the routes below and the bot API (routes/botApi.js): each takes the board's access
// ({ channel, permissions }, as boardAccess gives it) and the acting user's id, and throws
// ActionError when refused. Bodies are camelCase, as the app sends them.

const requireEditTasks = (access) => {
  if (!has(access.permissions, PERMISSIONS.EDIT_TASKS)) throw new ActionError(403, "You don't have permission to do that");
};
const assigneesError = () => new ActionError(400, `Assignees must be up to ${MAX_ASSIGNEES} people who can see this list`);

// { title, description?, dueDate?, assigneeIds?, parentId? }: at the end of its parent's
// subtasks (or of the board). Resolves to the new task.
async function createTask(access, actorId, body = {}) {
  requireEditTasks(access);
  const { channel } = access;
  const title = cleanTitle(body.title);
  if (!title) throw new ActionError(400, `Task titles are 1–${MAX_TITLE} characters`);
  const description = cleanDescription(body.description);
  if (description === false) throw new ActionError(400, `Descriptions are at most ${MAX_DESCRIPTION} characters`);
  const dueDate = cleanDueDate(body.dueDate);
  if (dueDate === false) throw new ActionError(400, 'Invalid due date');
  const assignees = await cleanAssignees(body.assigneeIds ?? [], channel);
  if (assignees === false) throw assigneesError();
  const parentId = body.parentId ?? null;
  if (!(await checkParent(parentId, channel.id))) throw new ActionError(400, 'Invalid parent task');
  if (await depthOf(parentId) + 1 > MAX_DEPTH) throw new ActionError(400, `Tasks nest at most ${MAX_DEPTH} levels deep`);

  const result = await db.transaction(async () => {
    const { count } = await db.get('SELECT COUNT(*) AS count FROM guild_tasks WHERE channel_id = ?', [channel.id]);
    if (count >= MAX_TASKS_PER_BOARD) return null;
    const { max } = await db.get(
      'SELECT MAX(position) AS max FROM guild_tasks WHERE channel_id = ? AND parent_id IS ?',
      [channel.id, parentId]
    );
    const at = now();
    const { lastID } = await db.run(
      `INSERT INTO guild_tasks (channel_id, parent_id, position, title, description, due_date, created_by, created_at, updated_at)
       VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)`,
      [channel.id, parentId, max == null ? 0 : max + 1, title, description ?? null, dueDate ?? null, actorId, at, at]
    );
    const added = await setAssignees(lastID, assignees, actorId);
    return { id: lastID, added };
  });
  if (!result) throw new ActionError(400, `A list holds at most ${MAX_TASKS_PER_BOARD} tasks`);

  const task = await getTask(result.id);
  // `created` tells the bot gateway a new task from a changed one (the app needn't know).
  await sendToChannel(channel, event(access, 'guild_task_upsert', { task, created: true }));
  notifyAssigned(task, channel, { id: actorId }, result.added).catch((err) => console.error('Task notification failed:', err.message));
  return task;
}

// Any of { title, description, dueDate, assigneeIds, completed }. Resolves to the task.
async function updateTask(access, task, actorId, body = {}) {
  requireEditTasks(access);
  const { channel } = access;
  const updates = [];
  const params = [];
  if (body.title !== undefined) {
    const title = cleanTitle(body.title);
    if (!title) throw new ActionError(400, `Task titles are 1–${MAX_TITLE} characters`);
    updates.push('title = ?');
    params.push(title);
  }
  const description = cleanDescription(body.description);
  if (description === false) throw new ActionError(400, `Descriptions are at most ${MAX_DESCRIPTION} characters`);
  if (description !== undefined) {
    updates.push('description = ?');
    params.push(description);
  }
  const dueDate = cleanDueDate(body.dueDate);
  if (dueDate === false) throw new ActionError(400, 'Invalid due date');
  if (dueDate !== undefined) {
    updates.push('due_date = ?');
    params.push(dueDate);
  }
  if (body.completed !== undefined) {
    if (typeof body.completed !== 'boolean') throw new ActionError(400, 'completed must be true or false');
    // Completing a completed task keeps who did it first and when.
    if (body.completed !== Boolean(task.completed_at)) {
      updates.push('completed_at = ?', 'completed_by = ?');
      params.push(body.completed ? now() : null, body.completed ? actorId : null);
    }
  }
  const assignees = await cleanAssignees(body.assigneeIds, channel);
  if (assignees === false) throw assigneesError();

  const added = await db.transaction(async () => {
    if (updates.length) {
      await db.run(`UPDATE guild_tasks SET ${updates.join(', ')}, updated_at = ? WHERE id = ?`, [...params, now(), task.id]);
    }
    return assignees ? setAssignees(task.id, assignees, actorId) : [];
  });

  const updated = await getTask(task.id);
  await sendToChannel(channel, event(access, 'guild_task_upsert', { task: updated }));
  notifyAssigned(updated, channel, { id: actorId }, added).catch((err) => console.error('Task notification failed:', err.message));
  // XP for completing it, once per task whoever completes it again (never a bot: guildLevels.js).
  if (body.completed === true && !task.completed_at) {
    await levels.award(channel.guild_id, actorId, 'taskCompleted', { key: `task:${task.id}` });
  }
  return updated;
}

// { parentId, beforeId }: under `parentId` (null: the top level), just before its subtask
// `beforeId` (null: last). Not into itself or its own subtasks, nor deeper than MAX_DEPTH.
// Resolves to the siblings' new { id, parent_id, position }.
async function moveTask(access, task, { parentId = null, beforeId = null } = {}) {
  requireEditTasks(access);
  const { channel } = access;
  parentId ??= null;
  beforeId ??= null;
  if (!(await checkParent(parentId, channel.id))) throw new ActionError(400, 'Invalid parent task');
  if (beforeId != null && (!Number.isInteger(beforeId) || beforeId === task.id)) throw new ActionError(400, 'Invalid position');
  // Checked in the transaction that moves it, so two moves at once can't make a loop.
  const placed = await db.transaction(async () => {
    if (parentId != null && (await subtreeIds(task.id)).includes(parentId)) return { error: "A task can't go inside its own subtasks" };
    if (await depthOf(parentId) + await heightOf(task.id) > MAX_DEPTH) return { error: `Tasks nest at most ${MAX_DEPTH} levels deep` };
    return await placeTask(channel.id, task.id, parentId, beforeId) || { error: 'Invalid position' };
  });
  if (placed.error) throw new ActionError(400, placed.error);
  await sendToChannel(channel, event(access, 'guild_tasks_move', { tasks: placed }));
  return placed;
}

// Deletes the task, its subtasks and their comments. Resolves to their ids.
async function deleteTask(access, task) {
  requireEditTasks(access);
  const ids = await db.transaction(async () => {
    const all = await subtreeIds(task.id);
    await deleteTaskRows(all);
    return all;
  });
  await sendToChannel(access.channel, event(access, 'guild_task_delete', { ids }));
  return ids;
}

const COMMENT_SELECT = `
  SELECT c.id, c.task_id, c.channel_id, c.sender_id, c.content, c.timestamp, c.edited_at,
    u.username AS sender_username, u.display_name AS sender_display_name
  FROM guild_task_comments c LEFT JOIN users u ON u.id = c.sender_id`;

const getComment = (id) => (Number.isInteger(id) ? db.get(`${COMMENT_SELECT} WHERE c.id = ?`, [id]) : null);

// Oldest first.
const taskComments = (taskId) => db.all(`${COMMENT_SELECT} WHERE c.task_id = ? ORDER BY c.id`, [taskId]);

function cleanComment(content) {
  if (typeof content !== 'string') return null;
  const trimmed = content.trim();
  return trimmed && content.length <= MAX_COMMENT ? trimmed : null;
}

// Send Messages. Resolves to the new comment.
async function addComment(access, task, actorId, content) {
  if (!has(access.permissions, PERMISSIONS.SEND_MESSAGES)) throw new ActionError(403, "You don't have permission to do that");
  const text = cleanComment(content);
  if (!text) throw new ActionError(400, `Comments are 1–${MAX_COMMENT} characters`);
  // Counted in the transaction that adds one, so two at once can't both take the last place.
  const lastID = await db.transaction(async () => {
    const { count } = await db.get('SELECT COUNT(*) AS count FROM guild_task_comments WHERE task_id = ?', [task.id]);
    if (count >= MAX_COMMENTS_PER_TASK) return null;
    return (await db.run(
      'INSERT INTO guild_task_comments (task_id, channel_id, sender_id, content, timestamp) VALUES (?, ?, ?, ?, ?)',
      [task.id, access.channel.id, actorId, text, now()]
    )).lastID;
  });
  if (lastID == null) throw new ActionError(400, `A task has at most ${MAX_COMMENTS_PER_TASK} comments`);
  const comment = await getComment(lastID);
  await sendToChannel(access.channel, event(access, 'guild_task_comment_new', { taskId: task.id, comment }));
  return comment;
}

// The author only. Resolves to the comment.
async function editComment(access, comment, actorId, content) {
  if (comment.sender_id !== actorId) throw new ActionError(403, "You don't have permission to do that");
  const text = cleanComment(content);
  if (!text) throw new ActionError(400, `Comments are 1–${MAX_COMMENT} characters`);
  await db.run('UPDATE guild_task_comments SET content = ?, edited_at = ? WHERE id = ?', [text, now(), comment.id]);
  const edited = await getComment(comment.id);
  await sendToChannel(access.channel, event(access, 'guild_task_comment_edit', { taskId: edited.task_id, comment: edited }));
  return edited;
}

// The author, or Manage Messages.
async function deleteComment(access, comment, actorId) {
  if (comment.sender_id !== actorId && !has(access.permissions, PERMISSIONS.MANAGE_MESSAGES)) {
    throw new ActionError(403, "You don't have permission to do that");
  }
  await db.run('DELETE FROM guild_task_comments WHERE id = ?', [comment.id]);
  await sendToChannel(access.channel, event(access, 'guild_task_comment_delete', {
    taskId: comment.task_id, commentId: comment.id,
  }));
}

// ---- Tasks ----

router.get('/channels/:channelId/tasks', authenticateJWT, requireBoard, async (req, res) => {
  res.json(await boardTasks(req.access.channel.id));
});

router.post('/channels/:channelId/tasks', authenticateJWT, limit('tasks'), requireBoard, withActionErrors(async (req, res) => {
  res.status(201).json(await createTask(req.access, req.user.id, req.body ?? {}));
}));

router.patch('/tasks/:taskId', authenticateJWT, requireTask, withActionErrors(async (req, res) => {
  res.json(await updateTask(req.access, req.task, req.user.id, req.body ?? {}));
}));

router.put('/tasks/:taskId/move', authenticateJWT, requireTask, withActionErrors(async (req, res) => {
  res.json({ tasks: await moveTask(req.access, req.task, req.body ?? {}) });
}));

router.delete('/tasks/:taskId', authenticateJWT, requireTask, withActionErrors(async (req, res) => {
  res.json({ ids: await deleteTask(req.access, req.task) });
}));

// ---- Comments ----

router.get('/tasks/:taskId/comments', authenticateJWT, requireTask, async (req, res) => {
  res.json(await taskComments(req.task.id));
});

router.post('/tasks/:taskId/comments', authenticateJWT, limit('taskComments'), requireTask, withActionErrors(async (req, res) => {
  res.status(201).json(await addComment(req.access, req.task, req.user.id, req.body?.content));
}));

// req.comment and req.access for the comment in the URL.
async function requireComment(req, res, next) {
  const comment = await getComment(Number(req.params.commentId));
  const access = comment && await boardAccess(comment.channel_id, req.user.id);
  if (!access) return notFound(res, 'Comment');
  req.comment = comment;
  req.access = access;
  next();
}

router.patch('/task-comments/:commentId', authenticateJWT, requireComment, withActionErrors(async (req, res) => {
  res.json(await editComment(req.access, req.comment, req.user.id, req.body?.content));
}));

router.delete('/task-comments/:commentId', authenticateJWT, requireComment, withActionErrors(async (req, res) => {
  await deleteComment(req.access, req.comment, req.user.id);
  res.json({ success: true });
}));

module.exports = router;
module.exports.boardAccess = boardAccess;
module.exports.createTask = createTask;
module.exports.updateTask = updateTask;
module.exports.moveTask = moveTask;
module.exports.deleteTask = deleteTask;
module.exports.getComment = getComment;
module.exports.taskComments = taskComments;
module.exports.addComment = addComment;
module.exports.editComment = editComment;
module.exports.deleteComment = deleteComment;
