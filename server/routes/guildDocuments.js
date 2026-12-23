const express = require('express');
const db = require('../db');
const { authenticateJWT } = require('../auth');
const { PERMISSIONS, has } = require('../permissions');
const { getChannelAccess, sendToChannel } = require('../guilds');
const { logAudit } = require('../auditLog');
const { releaseUploads } = require('../uploads');
const levels = require('../guildLevels');
const collab = require('../documentCollab');
const { limit } = require('../guildLimits');
const { ActionError, withActionErrors } = require('../actionError');
const {
  MAX_TITLE,
  MAX_CONTENT,
  MAX_DOCUMENTS_PER_CHANNEL,
  MAX_REACTIONS_PER_USER,
  MAX_EMOJI_LENGTH,
  channelDocuments,
  documentCard,
  getDocument,
  linkDocumentUploads,
  cleanTitle,
  cleanContent,
  cleanCover,
  deleteDocumentRows,
} = require('../guildDocuments');

// Document channels: documents and their reactions (replies are guild messages, see
// routes/guildMessages.js). The channel's permissions decide: View Channel sees the feed
// (without it, 404), Create Documents writes new ones and edits your own (and others' that
// their author opened to editing), Manage Messages edits and deletes anyone's, Add Reactions
// reacts. Editing is live (documentCollab.js, the /collab routes): everyone editing a document
// sees the others' changes and cursors as they happen, and the server saves. A whole-document
// save (PATCH) still works, needing the `version` you last saw, so it never silently
// overwrites someone else's (409 with the newer document). Events go to whoever can see the
// channel.
const router = express.Router();

const now = () => Math.floor(Date.now() / 1000);
const forbidden = (res) => res.status(403).json({ error: "You don't have permission to do that" });
const notFound = (res, what = 'Document') => res.status(404).json({ error: `${what} not found` });

// The channel as the caller sees it ({ channel, member, permissions }), or null if it isn't a
// document channel they can see.
async function docChannelAccess(channelId, userId) {
  const access = await getChannelAccess(channelId, userId);
  if (!access || access.channel.type !== 'doc' || !has(access.permissions, PERMISSIONS.VIEW_CHANNEL)) return null;
  return access;
}

async function requireDocChannel(req, res, next) {
  const access = await docChannelAccess(Number(req.params.channelId), req.user.id);
  if (!access) return notFound(res, 'Channel');
  req.access = access;
  next();
}

// req.document and req.access for the document in the URL (404 if the caller can't see it).
async function requireDocument(req, res, next) {
  const document = await getDocument(Number(req.params.documentId));
  const access = document && await docChannelAccess(document.channel_id, req.user.id);
  if (!access) return notFound(res);
  req.document = document;
  req.access = access;
  next();
}

// Deleting, and opening a document to everyone's editing: its author with Create Documents, or
// anyone with Manage Messages.
const managing = (permissions, document, userId) => has(permissions, PERMISSIONS.MANAGE_MESSAGES)
  || (document.created_by === userId && has(permissions, PERMISSIONS.CREATE_DOCUMENTS));
// Editing: those, and anyone with Create Documents once the author opened it to editing (the
// live session's say, when it's being edited: newer than the saved row).
const editing = (permissions, document, userId) => managing(permissions, document, userId)
  || (Boolean(collab.openEditingOf(document.id) ?? document.open_editing) && has(permissions, PERMISSIONS.CREATE_DOCUMENTS));
const mayManage = (req) => managing(req.access.permissions, req.document, req.user.id);
const mayChange = (req) => editing(req.access.permissions, req.document, req.user.id);

const event = (access, type, fields) => ({ type, guildId: access.channel.guild_id, channelId: access.channel.id, ...fields });

async function announceCard(access, documentId, extra = {}) {
  await sendToChannel(access.channel, event(access, 'guild_document_upsert', { document: await documentCard(documentId), ...extra }));
}

// ---- Actions ----
// Shared by the routes below and the bot API (routes/botApi.js): each takes the channel's access
// ({ channel, permissions }, as docChannelAccess gives it) and the acting user's id, and throws
// ActionError when refused.

const refused = () => new ActionError(403, "You don't have permission to do that");
const titleError = () => new ActionError(400, `Titles are 1–${MAX_TITLE} characters`);
const contentError = () => new ActionError(400, `Documents are at most ${MAX_CONTENT} characters`);
const coverError = () => new ActionError(400, 'Invalid cover image');

// { title, cover?, content?, open_editing? }. Resolves to the new document.
async function createDocument(access, actorId, body = {}) {
  if (!has(access.permissions, PERMISSIONS.CREATE_DOCUMENTS)) throw refused();
  const title = cleanTitle(body.title);
  if (!title) throw titleError();
  const content = cleanContent(body.content ?? '');
  if (content === null) throw contentError();
  const cover = cleanCover(body.cover);
  if (cover === false) throw coverError();

  const { channel } = access;
  const id = await db.transaction(async () => {
    const { count } = await db.get('SELECT COUNT(*) AS count FROM guild_documents WHERE channel_id = ?', [channel.id]);
    if (count >= MAX_DOCUMENTS_PER_CHANNEL) return null;
    const at = now();
    const { lastID } = await db.run(
      `INSERT INTO guild_documents (channel_id, title, cover, content, created_by, created_at, updated_by, updated_at, open_editing)
       VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)`,
      [channel.id, title, cover ?? null, content, actorId, at, actorId, at, body.open_editing ? 1 : 0]
    );
    await linkDocumentUploads(lastID);
    return lastID;
  });
  if (!id) throw new ActionError(400, `A channel holds at most ${MAX_DOCUMENTS_PER_CHANNEL} documents`);
  // `created` tells the bot gateway a new document from a changed one (the app needn't know).
  await announceCard(access, id, { created: true });
  await levels.award(channel.guild_id, actorId, 'documentCreated', { per: `document:${actorId}` });
  return getDocument(id);
}

// { version, title?, cover?, content?, open_editing? }: `version` is the one the edit started
// from (409 with the newer `document` when someone saved since). Anything the live session (if
// any) hasn't saved yet counts as a newer save; a save that goes through ends the session (its
// editors load the document again). With `versionOptional` (the bot API) a missing `version`
// means "whatever is saved now". Resolves to the document.
async function updateDocument(access, document, actorId, body = {}, { versionOptional = false } = {}) {
  if (!editing(access.permissions, document, actorId)) throw refused();
  const changes = {};
  if (body.open_editing !== undefined) {
    if (!managing(access.permissions, document, actorId)) throw refused();
    changes.open_editing = body.open_editing ? 1 : 0;
  }
  if (body.title !== undefined) {
    changes.title = cleanTitle(body.title);
    if (!changes.title) throw titleError();
  }
  if (body.content !== undefined) {
    changes.content = cleanContent(body.content);
    if (changes.content === null) throw contentError();
  }
  const cover = cleanCover(body.cover);
  if (cover === false) throw coverError();
  if (cover !== undefined) changes.cover = cover;
  const versionGiven = body.version !== undefined && body.version !== null;
  if (versionGiven ? !Number.isInteger(body.version) : !versionOptional) throw new ActionError(400, 'Missing version');

  await collab.flush(document.id);
  const version = versionGiven
    ? body.version
    : (await db.get('SELECT version FROM guild_documents WHERE id = ?', [document.id]))?.version;
  const saved = await db.transaction(async () => {
    const sets = Object.keys(changes).map((column) => `${column} = ?`);
    const { changes: updated } = await db.run(
      `UPDATE guild_documents SET ${[...sets, 'updated_by = ?', 'updated_at = ?', 'version = version + 1'].join(', ')}
       WHERE id = ? AND version = ?`,
      [...Object.values(changes), actorId, now(), document.id, version]
    );
    if (updated) await linkDocumentUploads(document.id);
    return updated > 0;
  });
  if (saved) releaseUploads();
  if (!saved) {
    const newer = await getDocument(document.id);
    if (!newer) throw new ActionError(404, 'Document not found');
    throw new ActionError(409, 'Someone else saved this document since you opened it', null, { document: newer });
  }
  await collab.closeSession(document.id);
  const updated = await getDocument(document.id);
  await sendToChannel(access.channel, event(access, 'guild_document_update', { document: updated }));
  await announceCard(access, document.id);
  return updated;
}

// With its replies and reactions. In the audit log like a message delete (never its text).
// Resolves to the ids of the replies deleted with it.
async function deleteDocument(access, document, actorId) {
  if (!managing(access.permissions, document, actorId)) throw refused();
  const { channel } = access;
  await collab.closeSession(document.id);
  const replyIds = await db.transaction(async () => {
    await logAudit({
      guildId: channel.guild_id,
      action: 'document_delete',
      actorId,
      targetType: 'user',
      targetId: document.created_by,
      channelId: channel.id,
      details: { documentId: document.id, createdAt: document.created_at, channelName: channel.name },
    });
    return deleteDocumentRows(document.id);
  });
  releaseUploads();
  await sendToChannel(channel, event(access, 'guild_document_delete', { documentId: document.id, replyIds }));
  return replyIds;
}

// A plain emoji, one of each per person (409 if already there). Resolves to the reaction
// ({ id, document_id, user_id, emoji, timestamp }).
async function addDocumentReaction(access, document, actorId, emoji) {
  if (!has(access.permissions, PERMISSIONS.ADD_REACTIONS)) throw refused();
  if (typeof emoji !== 'string' || !emoji || emoji.length > MAX_EMOJI_LENGTH || /\s/.test(emoji)) {
    throw new ActionError(400, 'Invalid reaction', 10014);
  }
  const { count } = await db.get(
    'SELECT COUNT(*) AS count FROM guild_document_reactions WHERE document_id = ? AND user_id = ?',
    [document.id, actorId]
  );
  if (count >= MAX_REACTIONS_PER_USER) throw new ActionError(400, 'Too many reactions on this document', 30010);
  const { changes, lastID } = await db.run(
    'INSERT OR IGNORE INTO guild_document_reactions (document_id, user_id, emoji, timestamp) VALUES (?, ?, ?, ?)',
    [document.id, actorId, emoji, now()]
  );
  if (!changes) throw new ActionError(409, 'Already reacted with that');
  const reaction = await db.get('SELECT id, document_id, user_id, emoji, timestamp FROM guild_document_reactions WHERE id = ?', [lastID]);
  await sendToChannel(access.channel, event(access, 'guild_document_reaction_add', { reaction }));
  return reaction;
}

// `reaction` ({ id, document_id, user_id, emoji }): only your own.
async function removeDocumentReaction(access, reaction, actorId) {
  if (reaction.user_id !== actorId) throw new ActionError(403, 'Not your reaction');
  await db.run('DELETE FROM guild_document_reactions WHERE id = ?', [reaction.id]);
  // `userId` and `emoji` are for the bot gateway (the app goes by the reaction's id).
  await sendToChannel(access.channel, event(access, 'guild_document_reaction_remove', {
    documentId: reaction.document_id, reactionId: reaction.id, userId: reaction.user_id, emoji: reaction.emoji,
  }));
}

// ---- Documents ----

// The feed: every document, newest first, without its content (`content_start` instead).
router.get('/channels/:channelId/documents', authenticateJWT, requireDocChannel, async (req, res) => {
  res.json(await channelDocuments(req.access.channel.id));
});

// { title, cover?, content?, open_editing? }
router.post('/channels/:channelId/documents', authenticateJWT, limit('documents'), requireDocChannel, withActionErrors(async (req, res) => {
  res.status(201).json(await createDocument(req.access, req.user.id, req.body ?? {}));
}));

router.get('/documents/:documentId', authenticateJWT, requireDocument, (req, res) => {
  res.json(req.document);
});

// { version, title?, cover?, content?, open_editing? } (see updateDocument).
router.patch('/documents/:documentId', authenticateJWT, requireDocument, withActionErrors(async (req, res) => {
  res.json(await updateDocument(req.access, req.document, req.user.id, req.body ?? {}));
}));

router.delete('/documents/:documentId', authenticateJWT, requireDocument, withActionErrors(async (req, res) => {
  await deleteDocument(req.access, req.document, req.user.id);
  res.json({ success: true, deletedId: req.document.id });
}));

// ---- Live editing (documentCollab.js) ----

// Those who may edit it; someone who no longer may is taken out of the session.
function requireEditor(req, res, next) {
  if (mayChange(req)) return next();
  const { session, clientID } = { ...req.query, ...req.body };
  collab.leave(req.document.id, req.user.id, { session, clientID });
  return forbidden(res);
}

// Runs a documentCollab call, its errors ({ status, extra }) as responses.
const collabRoute = (handler) => async (req, res) => {
  try {
    res.json(await handler(req));
  } catch (err) {
    if (!err.status) throw err;
    res.status(err.status).json({ error: err.message, ...err.extra });
  }
};

const collabRoutes = [authenticateJWT, requireDocument, requireEditor];

// Joins (or starts) the editing session: { clientID, doc?, basedOn? } (see collab.join).
router.post('/documents/:documentId/collab', ...collabRoutes, collabRoute((req) => (
  collab.join(req.document, req.user.id, req.body?.clientID, { doc: req.body?.doc, basedOn: req.body?.basedOn })
)));

// { session, clientID, version, steps }
router.post('/documents/:documentId/collab/steps', authenticateJWT, limit('collabSteps'), requireDocument, requireEditor, collabRoute((req) => (
  collab.receiveSteps(req.document.id, req.user.id, req.body ?? {})
)));

// ?session&clientID&since: the steps after version `since`.
router.get('/documents/:documentId/collab/steps', ...collabRoutes, collabRoute((req) => (
  collab.stepsSince(req.document.id, req.user.id, { ...req.query, since: Number(req.query.since) })
)));

// { session, clientID, version, anchor, head }: where your selection is; also a heartbeat.
router.post('/documents/:documentId/collab/presence', ...collabRoutes, collabRoute((req) => (
  collab.setPresence(req.document.id, req.user.id, req.body ?? {})
)));

// { session, clientID, title?, cover?, open_editing? }
router.post('/documents/:documentId/collab/details', ...collabRoutes, collabRoute(async (req) => {
  const body = req.body ?? {};
  const changes = {};
  const invalid = (message) => Object.assign(new Error(message), { status: 400 });
  if (body.title !== undefined) {
    changes.title = cleanTitle(body.title);
    if (!changes.title) throw invalid(`Titles are 1–${MAX_TITLE} characters`);
  }
  const cover = cleanCover(body.cover);
  if (cover === false) throw invalid('Invalid cover image');
  if (cover !== undefined) changes.cover = cover;
  if (body.open_editing !== undefined) {
    if (!mayManage(req)) throw Object.assign(new Error("You don't have permission to do that"), { status: 403 });
    changes.openEditing = Boolean(body.open_editing);
  }
  const result = collab.setDetails(req.document.id, req.user.id, body, changes);
  // Closed to editing: whoever may no longer edit leaves the session now.
  if (changes.openEditing === false) {
    for (const userId of collab.editorUserIds(req.document.id)) {
      const access = await docChannelAccess(req.document.channel_id, userId);
      if (!access || !editing(access.permissions, req.document, userId)) collab.removeUser(req.document.id, userId);
    }
  }
  return result;
}));

// { session, clientID }
router.post('/documents/:documentId/collab/leave', authenticateJWT, requireDocument, (req, res) => {
  collab.leave(req.document.id, req.user.id, req.body ?? {});
  res.json({ success: true });
});

// ---- Reactions (plain emoji, one of each per person) ----

router.post('/documents/:documentId/reactions', authenticateJWT, requireDocument, withActionErrors(async (req, res) => {
  res.status(201).json(await addDocumentReaction(req.access, req.document, req.user.id, req.body?.emoji));
}));

// Only your own reactions can be removed.
router.delete('/document-reactions/:reactionId', authenticateJWT, withActionErrors(async (req, res) => {
  const reactionId = Number(req.params.reactionId);
  const reaction = Number.isInteger(reactionId) && await db.get(
    `SELECT r.id, r.document_id, r.user_id, r.emoji, d.channel_id FROM guild_document_reactions r
     JOIN guild_documents d ON d.id = r.document_id WHERE r.id = ?`,
    [reactionId]
  );
  const access = reaction && await docChannelAccess(reaction.channel_id, req.user.id);
  if (!access) return notFound(res, 'Reaction');
  await removeDocumentReaction(access, reaction, req.user.id);
  res.json({ success: true });
}));

module.exports = router;
module.exports.docChannelAccess = docChannelAccess;
module.exports.createDocument = createDocument;
module.exports.updateDocument = updateDocument;
module.exports.deleteDocument = deleteDocument;
module.exports.addDocumentReaction = addDocumentReaction;
module.exports.removeDocumentReaction = removeDocumentReaction;
