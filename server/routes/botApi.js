const express = require('express');
const db = require('../db');
const { isVote, votesWithheld } = require('../polls');
const config = require('../config');
const { PERMISSIONS, CHANNEL_PERMISSIONS, has, channelPermissions } = require('../permissions');
const categoryPerms = require('../categoryOverrides');
const {
  getMember, getChannelAccess, getGuildLayout, getOverrides, getChannelViewers, removeMember, announceGuildUpdate,
} = require('../guilds');
const { sendToUserSockets, getStatus } = require('../sockets');
const { createLimiter } = require('../rateLimit');
const { ActionError } = require('../actionError');
const threads = require('../threads');
const bots = require('../bots');
const D = require('../discord');
const messages = require('./guildMessages');
const guildActions = require('./guilds');
const roleActions = require('./guildRoles');
const threadActions = require('./threads');
const webhooks = require('./webhooks');
const botMessages = require('../botMessages');
const commands = require('../commands');
const interactions = require('../interactions');
const guildEvents = require('../guildEvents');
const oauth = require('../oauth');
const botDms = require('../botDms');
const levels = require('../guildLevels');
const soundboard = require('../soundboard');
const taskActions = require('./guildTasks');
const { boardTasks, boardLabels, getLabel, getTask } = require('../guildTasks');
const sharp = require('sharp');
const documentActions = require('./guildDocuments');
const { channelDocuments, getDocument } = require('../guildDocuments');

// The bot API: Discord's REST API (https://discord.com/developers/docs/reference), for bots made
// in the developer portal (bots.js, docs/bots.md), at /api/v10 (and /api/v9), so Discord's
// libraries work by changing their base URL. Requests carry `Authorization: Bot <token>`. Ids,
// permissions and objects are Discord's shapes (discord.js); errors are Discord's
// ({ message, code, errors? }). Every action goes through the same functions as the app's own
// routes, with the bot as the member doing it, so a bot can do exactly what its roles allow.
// Bots are in guilds, and in DMs with people (botDms.js: not end-to-end encrypted, unlike
// people's DMs, which bots never see). Commands and interactions
// (buttons, selects, forms) are here too (commands.js, interactions.js). Not here (yet):
// webhooks by bot token, nicknames, timeouts, stickers, guild creation. List channels' tasks and
// document channels' documents are ours only (Discord has nothing like them), near the end.
const router = express.Router();
const fail = webhooks.fail;

// JSON bodies (index.js leaves /api/v<n>/ paths to us, so bad JSON gets Discord's error below);
// webhooks (also under /api/v<n>/) parse their own.
const json = express.json({ limit: '1mb' });
router.use((req, res, next) => (/^\/webhooks(\/|$)/.test(req.path) ? next() : json(req, res, next)));

// JSON answers say `application/json` and nothing more, as Discord's do: discord.py only reads a
// body as JSON when the type is exactly that (Express would add "; charset=utf-8"). Webhooks'
// answers under /api/v<n>/ too.
router.use((req, res, next) => {
  res.json = (body) => {
    const data = Buffer.from(JSON.stringify(body));
    res.setHeader('Content-Type', 'application/json');
    res.setHeader('Content-Length', String(data.length));
    res.end(data);
    return res;
  };
  next();
});

const now = () => Math.floor(Date.now() / 1000);
const API_VERSION = 10;

// ---- Auth and rate limits ----

// Per bot: 50 requests a second overall, and each route ("bucket") its own limit per channel or
// guild, with Discord's X-RateLimit-* headers so libraries pace themselves.
const globalLimiter = createLimiter({ windowMs: 1000, max: 50 });
const buckets = new Map();
function bucketLimiter(name, max, windowMs) {
  if (!buckets.has(name)) buckets.set(name, { limiter: createLimiter({ windowMs, max }), max });
  return buckets.get(name);
}

function rateLimited(res, retryAfterMs, global) {
  const seconds = retryAfterMs / 1000;
  res.set({ 'Retry-After': String(Math.ceil(seconds)), 'X-RateLimit-Scope': global ? 'global' : 'user' });
  if (global) res.set('X-RateLimit-Global', 'true');
  return res.status(429).json({ message: 'You are being rate limited.', retry_after: seconds, global, code: 0 });
}

async function botAuth(req, res, next) {
  const header = req.get('authorization') ?? '';
  if (!/^Bot\s+/i.test(header)) return fail(res, 401, 0, '401: Unauthorized');
  const bot = await bots.botForToken(header);
  if (!bot) return fail(res, 401, 0, '401: Unauthorized');
  if (config.rateLimitsEnabled) {
    const { allowed, retryAfterMs } = globalLimiter.hit(`bot:${bot.id}`);
    if (!allowed) return rateLimited(res, retryAfterMs, true);
  }
  req.bot = bot;
  next();
}

// A route's limit: `max` per `windowMs` per bot and per its channel or guild. Routes used with an
// interaction's token instead of the bot's (callbacks, follow-ups) count per application.
const limit = (name, max = 10, windowMs = 1000) => (req, res, next) => {
  if (!config.rateLimitsEnabled) return next();
  const major = req.params.channelId ?? req.params.guildId ?? '';
  const who = req.bot?.id ?? req.interaction?.application_id ?? `interaction:${req.params.interactionId ?? req.params.appId}`;
  const bucket = bucketLimiter(name, max, windowMs);
  const { allowed, retryAfterMs, remaining } = bucket.limiter.hit(`${who}:${major}`);
  res.set({
    'X-RateLimit-Limit': String(bucket.max),
    'X-RateLimit-Remaining': String(remaining),
    'X-RateLimit-Reset': ((Date.now() + retryAfterMs) / 1000).toFixed(3),
    'X-RateLimit-Reset-After': (retryAfterMs / 1000).toFixed(3),
    'X-RateLimit-Bucket': `${name}`,
  });
  if (!allowed) return rateLimited(res, retryAfterMs, false);
  next();
};

const auth = [botAuth];

// Login with Voicaw (oauth.js): req.login, the token `Bearer <token>` names, which must have
// `identify`. It works only on the routes that take it (users/@me, oauth2/@me).
async function loginAuth(req, res, next) {
  const login = await oauth.accessFor(req.get('authorization'));
  if (!login || !login.scopes.includes('identify')) return fail(res, 401, 0, '401: Unauthorized');
  req.login = login;
  next();
}

// The token routes take forms (RFC 6749; what Discord's examples send) as well as JSON, and are
// limited per address: they're where a client secret could be guessed.
const form = express.urlencoded({ extended: false, limit: '16kb' });
const tokenLimiter = createLimiter({ windowMs: 60 * 1000, max: 30 });
function tokenRoute(fn) {
  return [form, async (req, res) => {
    if (config.rateLimitsEnabled) {
      const { allowed, retryAfterMs } = tokenLimiter.hit(req.ip);
      if (!allowed) return rateLimited(res, retryAfterMs, false);
    }
    try {
      await fn(req, res);
    } catch (err) {
      if (!(err instanceof oauth.OAuthError)) throw err;
      if (err.error === 'invalid_client') res.set('WWW-Authenticate', 'Basic realm="Voicaw"');
      res.status(err.status).json({ error: err.error, error_description: err.message });
    }
  }];
}

// Runs a handler, answering refused actions, bad bodies and big uploads Discord's way.
const route = (fn) => async (req, res, next) => {
  try {
    await fn(req, res, next);
  } catch (err) {
    if (err instanceof ActionError) return fail(res, err.status, err.code, err.message);
    if (err instanceof botDms.BotDmError) return fail(res, err.status, err.code, err.message);
    if (err instanceof webhooks.FormError) return webhooks.failForm(res, err);
    if (err.tooLarge) return fail(res, 413, 40005, 'Request entity too large');
    throw err;
  }
};

const missingPermissions = () => new ActionError(403, 'Missing Permissions', 50013);
const requirePermission = (permissions, bit) => {
  if (!has(permissions, bit)) throw missingPermissions();
};

// ---- Loading what the URL names ----

// req.member: the bot as a member of :guildId.
async function inGuild(req, res, next) {
  const guildId = D.ourId(req.params.guildId);
  const member = guildId != null && await getMember(guildId, req.bot.id);
  if (!member) return fail(res, 404, 10004, 'Unknown Guild');
  req.member = member;
  next();
}

// req.access ({ channel, member, permissions }) for :channelId, a text, voice, list or document
// channel or a thread the bot can see; or req.category for a category id.
async function inChannel(req, res, next) {
  // A DM channel (botDms.js) only has the routes that take inDm, below.
  if (botDms.isDmChannelId(req.params.channelId)) return fail(res, 400, 50003, 'Cannot execute action on a DM channel');
  if (D.isCategoryId(req.params.channelId)) {
    const category = await db.get('SELECT * FROM guild_categories WHERE id = ?', [D.ourId(req.params.channelId, 'category')]);
    const member = category && await getMember(category.guild_id, req.bot.id);
    if (!member) return fail(res, 404, 10003, 'Unknown Channel');
    req.category = category;
    req.member = member;
    return next();
  }
  const id = D.ourId(req.params.channelId);
  const access = id != null && await getChannelAccess(id, req.bot.id);
  if (!access || !D.isBotChannel(access.channel) || !has(access.permissions, PERMISSIONS.VIEW_CHANNEL)) {
    return fail(res, 404, 10003, 'Unknown Channel');
  }
  req.access = access;
  req.member = access.member;
  next();
}

// As inChannel: text channels, threads and voice channels (their chats) all have messages, and
// document channels (their documents' replies, each naming its document: replyDocument); list
// channels don't.
async function inTextChannel(req, res, next) {
  await inChannel(req, res, () => {
    if (!req.access || req.access.channel.type === 'list') return fail(res, 400, 50024, 'Cannot execute action on this channel type');
    next();
  });
}

// req.message: :messageId in req.access's channel (the row the app's actions take).
async function inMessage(req, res, next) {
  const id = D.ourId(req.params.messageId);
  const message = id != null && await db.get(
    'SELECT id, channel_id, sender_id, content, timestamp, system, webhook_id, webhook_name, embeds, attachments, components, flags FROM guild_messages WHERE id = ? AND channel_id = ?',
    [id, req.access.channel.id]
  );
  if (!message) return fail(res, 404, 10008, 'Unknown Message');
  req.message = message;
  next();
}

// ---- Turning rows into Discord objects ----

async function everyoneRoleId(guildId) {
  return (await db.get('SELECT id FROM guild_roles WHERE guild_id = ? AND is_everyone = 1', [guildId]))?.id;
}

async function lastMessageId(channelId) {
  // Imported messages (guildImports.js) are old, whatever their ids.
  return (await db.get('SELECT MAX(id) AS id FROM guild_messages WHERE channel_id = ? AND import_id IS NULL', [channelId]))?.id ?? null;
}

// A channel (guild_channels row, or a thread) as Discord's.
async function channelOf(channel) {
  if (channel.type === 'thread') {
    const thread = await threads.getThread(channel.id);
    const members = await threads.memberIds(channel.id);
    return D.channelObject({ ...channel, ...thread, member_count: members.length }, { lastMessageId: await lastMessageId(channel.id) });
  }
  const row = await db.get('SELECT * FROM guild_channels WHERE id = ?', [channel.id]);
  const overrides = (await getOverrides({ channelIds: [channel.id] })).get(channel.id) ?? [];
  return D.channelObject(row, {
    everyoneRoleId: await everyoneRoleId(row.guild_id),
    overrides,
    lastMessageId: await lastMessageId(row.id),
  });
}

// Messages (MESSAGE_SELECT rows) as Discord's, for this bot.
async function messageObjects(req, rows) {
  return D.messageObjects(await messages.withReactions(rows), { botId: req.bot.id });
}

async function loadMessage(req, id) {
  const row = await db.get(`${messages.MESSAGE_SELECT} WHERE m.id = ?`, [id]);
  return row ? (await messageObjects(req, [row]))[0] : null;
}

async function userRow(id) {
  return db.get(`SELECT ${D.USER_COLUMNS} FROM users u WHERE u.id = ?`, [id]);
}

// Whether the bot shares a guild with `userId` (bots only see people through their guilds).
async function sharesGuild(botId, userId) {
  return Boolean(await db.get(
    'SELECT 1 FROM guild_members a JOIN guild_members b ON a.guild_id = b.guild_id WHERE a.user_id = ? AND b.user_id = ?',
    [botId, userId]
  ));
}

function gatewayUrl(req) {
  const host = req.get('host') ?? '';
  const secure = req.get('x-forwarded-proto') === 'https' || !/^(localhost|127\.|\[::1\])/.test(host);
  return `${secure ? 'wss' : 'ws'}://${host}/api/gateway`;
}

async function applicationObject(app) {
  const owner = await userRow(app.owner_id);
  const bot = await userRow(app.id);
  const { count } = await db.get('SELECT COUNT(*) AS count FROM guild_members WHERE user_id = ?', [app.id]);
  return {
    id: String(app.id),
    name: app.name,
    icon: bot.avatar ?? null,
    description: app.description ?? '',
    summary: '',
    type: null,
    bot_public: Boolean(app.public),
    bot_require_code_grant: false,
    verify_key: '',
    flags: 0,
    team: null,
    owner: D.userObject(owner),
    bot: D.userObject(bot),
    approximate_guild_count: count,
    install_params: { scopes: ['bot'], permissions: '0' },
    redirect_uris: [],
    tags: [],
  };
}

// ---- Gateway, users, applications ----

router.get('/gateway', (req, res) => res.json({ url: gatewayUrl(req) }));

router.get('/gateway/bot', auth, (req, res) => {
  res.json({
    url: gatewayUrl(req),
    shards: 1,
    session_start_limit: { total: 1000, remaining: 1000, reset_after: 86400000, max_concurrency: 1 },
  });
});

// The bot, or with `Bearer <token>` from Login with Voicaw (identify) the person who logged in.
router.get('/users/@me', (req, res, next) => (/^Bearer\s/i.test(req.get('authorization') ?? '') ? loginAuth(req, res, next) : botAuth(req, res, next)), route(async (req, res) => {
  if (req.login) return res.json({ ...D.userObject(await userRow(req.login.user_id)), mfa_enabled: false, locale: 'en-GB' });
  res.json({ ...D.userObject(await userRow(req.bot.id)), verified: true, mfa_enabled: false, email: null, locale: 'en-GB' });
}));

// `username` (the application's name) and `avatar` (image data, or null).
// Name changes are limited to 2 an hour, as in Discord; pictures aren't.
const usernameLimit = limit('username', 2, 60 * 60 * 1000);
router.patch('/users/@me', auth, webhooks.parseBody, (req, res, next) => (req.body?.username !== undefined ? usernameLimit(req, res, next) : next()), route(async (req, res) => {
  const body = req.body ?? {};
  if (body.username !== undefined) {
    const error = await bots.updateApplication(req.bot.application, { name: body.username });
    if (error) throw new webhooks.FormError(['username'], error, 'BASE_TYPE_BAD_LENGTH');
  }
  if (body.avatar !== undefined) {
    const { setAvatarFrom, removeAvatar } = require('../avatars');
    if (body.avatar === null) {
      await removeAvatar(req.bot.id);
    } else {
      const match = typeof body.avatar === 'string' && body.avatar.match(/^data:image\/[a-z0-9.+-]+;base64,([A-Za-z0-9+/=\s]+)$/i);
      if (!match) throw new webhooks.FormError(['avatar'], 'Invalid image data', 'IMAGE_INVALID');
      try {
        await setAvatarFrom(req.bot.id, Buffer.from(match[1], 'base64'));
      } catch (err) {
        if (err.name === 'AvatarImageError') throw new webhooks.FormError(['avatar'], err.message, 'IMAGE_INVALID');
        throw err;
      }
    }
    await bots.announceProfile(req.bot.id);
  }
  res.json(D.userObject(await userRow(req.bot.id)));
}));

router.get('/users/@me/guilds', auth, route(async (req, res) => {
  const max = Math.min(Math.max(Number(req.query.limit) || 200, 1), 200);
  const after = D.ourId(req.query.after) ?? 0;
  const rows = await db.all(
    `SELECT g.id, g.name, g.owner, g.icon_version FROM guilds g JOIN guild_members gm ON gm.guild_id = g.id
     WHERE gm.user_id = ? AND g.id > ? ORDER BY g.id LIMIT ?`,
    [req.bot.id, after, max]
  );
  const result = [];
  for (const guild of rows) {
    const member = await getMember(guild.id, req.bot.id);
    result.push({
      id: String(guild.id),
      name: guild.name,
      icon: guild.icon_version > 0 ? `v${guild.icon_version}` : null,
      banner: null,
      owner: false,
      permissions: D.toDiscordPermissions(member.permissions),
      features: [],
    });
  }
  res.json(result);
}));

router.delete('/users/@me/guilds/:guildId', auth, inGuild, route(async (req, res) => {
  await removeMember(req.member.guild.id, req.bot.id);
  res.status(204).end();
}));

// Anyone the bot shares a guild with (or itself).
router.get('/users/:userId', auth, route(async (req, res) => {
  const id = D.ourId(req.params.userId);
  const user = id != null && await userRow(id);
  if (!user || (id !== req.bot.id && !(await sharesGuild(req.bot.id, id)))) return fail(res, 404, 10013, 'Unknown User');
  res.json(D.userObject(user));
}));

// ---- DMs (botDms.js): not end-to-end encrypted, unlike people's ----

// Opens (or finds) the DM with `recipient_id`: someone the bot shares a guild with, who hasn't
// blocked it or turned bot DMs off (else 50007).
router.post('/users/@me/channels', auth, limit('dm-create', 5, 5000), route(async (req, res) => {
  const userId = D.ourId(req.body?.recipient_id);
  if (userId == null) throw new webhooks.FormError(['recipient_id'], 'Value is not snowflake.', 'NUMBER_TYPE_COERCE');
  await botDms.checkAllowed(req.bot.id, userId);
  res.json(await botDms.apiChannel(await botDms.openDm(req.bot.id, userId)));
}));

// req.dm: the bot's DM channel :channelId. Any other channel goes on to the guild routes.
async function inDm(req, res, next) {
  if (!botDms.isDmChannelId(req.params.channelId)) return next('route');
  const dm = await botDms.getDm(botDms.dmIdFromApi(req.params.channelId));
  if (!dm || dm.bot_id !== req.bot.id) return fail(res, 404, 10003, 'Unknown Channel');
  req.dm = dm;
  next();
}

// req.dmMessage: :messageId in req.dm.
async function inDmMessage(req, res, next) {
  const id = botDms.messageIdFromApi(req.params.messageId);
  const row = id != null && await botDms.getMessage(req.dm.id, id);
  if (!row) return fail(res, 404, 10008, 'Unknown Message');
  req.dmMessage = row;
  next();
}

router.get('/channels/:channelId', auth, inDm, route(async (req, res) => {
  res.json(await botDms.apiChannel(req.dm));
}));

// before / after / around (the newest page around it) and limit, as Discord's; newest first.
router.get('/channels/:channelId/messages', auth, inDm, limit('messages-get', 10, 1000), route(async (req, res) => {
  const max = Math.min(Math.max(Number(req.query.limit) || 50, 1), 100);
  const ours = (value) => (value != null ? botDms.messageIdFromApi(value) : null);
  let rows;
  if (req.query.after != null) {
    rows = await botDms.listMessages(req.dm.id, { after: ours(req.query.after) ?? 0, limit: max });
  } else if (req.query.around != null) {
    const around = ours(req.query.around) ?? 0;
    rows = [
      ...await botDms.listMessages(req.dm.id, { before: around + 1, limit: Math.ceil(max / 2) }),
      ...await botDms.listMessages(req.dm.id, { after: around, limit: Math.floor(max / 2) }),
    ];
  } else {
    rows = await botDms.listMessages(req.dm.id, { before: ours(req.query.before), limit: max });
  }
  res.json((await botDms.apiMessages(rows, req.bot.id)).reverse());
}));

router.get('/channels/:channelId/messages/:messageId', auth, inDm, inDmMessage, route(async (req, res) => {
  res.json((await botDms.apiMessages([req.dmMessage], req.bot.id))[0]);
}));

// Content, embeds and files, as in a guild; no components (nothing in a DM could answer them
// yet). A reply's message_reference is ignored: DMs have no replies on Voicaw yet.
router.post('/channels/:channelId/messages', auth, inDm, limit('message-create', 5, 5000), webhooks.parseBody, route(async (req, res) => {
  const built = await readBody(() => botMessages.readNewMessage(req));
  if (built.components.length) {
    throw new webhooks.FormError(['components'], "Components aren't supported in DMs on Voicaw", 'BASE_TYPE_CHOICES');
  }
  const row = await botDms.createMessage(req.dm, req.bot.id, built);
  const [object] = await botDms.apiMessages([row], req.bot.id);
  res.json({ ...object, ...(built.body.nonce != null ? { nonce: built.body.nonce } : {}) });
}));

router.patch('/channels/:channelId/messages/:messageId', auth, inDm, limit('message-edit', 5, 5000), webhooks.parseBody, inDmMessage, route(async (req, res) => {
  const old = req.dmMessage;
  if (old.sender_id !== req.bot.id) return fail(res, 403, 50005, 'Cannot edit a message authored by another user');
  const edit = await readBody(() => botMessages.readEdit(req, { ...old, components: [] }));
  if (edit.components.length) {
    throw new webhooks.FormError(['components'], "Components aren't supported in DMs on Voicaw", 'BASE_TYPE_CHOICES');
  }
  const row = await botDms.editMessage(req.dm, old.id, edit);
  res.json((await botDms.apiMessages([row], req.bot.id))[0]);
}));

// Only its own: the person's messages are theirs.
router.delete('/channels/:channelId/messages/:messageId', auth, inDm, limit('message-delete', 5, 1000), inDmMessage, route(async (req, res) => {
  if (req.dmMessage.sender_id !== req.bot.id) return fail(res, 403, 50003, 'Cannot execute action on a DM channel');
  await botDms.deleteMessage(req.dm, req.dmMessage.id);
  res.status(204).end();
}));

// Typing shows nothing in a DM yet; accepted so libraries' typing() works.
router.post('/channels/:channelId/typing', auth, inDm, (req, res) => res.status(204).end());

router.get(['/applications/@me', '/oauth2/applications/@me'], auth, route(async (req, res) => {
  res.json(await applicationObject(req.bot.application));
}));

// ---- Login with Voicaw (oauth.js) ----

// A code (grant_type authorization_code) or refresh token (refresh_token) for an access token,
// with the application's client_id and client_secret (in the body or HTTP Basic).
router.post('/oauth2/token', ...tokenRoute(async (req, res) => {
  res.set('Cache-Control', 'no-store');
  res.json(await oauth.exchange(req));
}));

router.post('/oauth2/token/revoke', ...tokenRoute(async (req, res) => {
  await oauth.revoke(req);
  res.json({});
}));

// The token's application, scopes, expiry and person, as Discord's.
router.get('/oauth2/@me', loginAuth, route(async (req, res) => {
  const app = await db.get('SELECT * FROM bot_applications WHERE id = ?', [req.login.application_id]);
  const bot = await userRow(app.id);
  res.json({
    application: { id: String(app.id), name: app.name, icon: bot?.avatar ?? null, description: app.description ?? '', bot_public: Boolean(app.public), bot_require_code_grant: false, verify_key: '', flags: 0 },
    scopes: req.login.scopes,
    expires: new Date(req.login.expires_at * 1000).toISOString(),
    user: D.userObject(await userRow(req.login.user_id)),
  });
}));

// ---- Application commands (commands.js) ----

// The bot's own application, and for guild commands a guild it's in: req.commandGuildId (0 for
// its commands everywhere).
async function ownCommands(req, res, next) {
  if (req.params.appId !== String(req.bot.id)) return fail(res, 403, 50001, 'Missing Access');
  req.commandGuildId = 0;
  if (req.params.guildId !== undefined) {
    const guildId = D.ourId(req.params.guildId);
    if (guildId == null || !(await getMember(guildId, req.bot.id))) return fail(res, 403, 50001, 'Missing Access');
    req.commandGuildId = guildId;
  }
  next();
}

const COMMANDS = ['/applications/:appId/commands', '/applications/:appId/guilds/:guildId/commands'];
const COMMAND = COMMANDS.map((p) => `${p}/:commandId`);
const commandBucket = limit('commands', 10, 20000);

async function commandOr404(req) {
  const row = await commands.getCommand(req.bot.id, req.commandGuildId, D.ourId(req.params.commandId) ?? -1);
  if (!row) throw new ActionError(404, 'Unknown application command', 10063);
  return row;
}

router.get(COMMANDS, auth, ownCommands, route(async (req, res) => {
  res.json((await commands.listCommands(req.bot.id, req.commandGuildId)).map(commands.commandObject));
}));

// Discord's create: replaces the command with the same type and name if there is one (200), else 201.
router.post(COMMANDS, auth, commandBucket, ownCommands, route(async (req, res) => {
  const { row, created } = await commands.saveCommand(req.bot.id, req.commandGuildId, commands.cleanCommand(req.body));
  res.status(created ? 201 : 200).json(commands.commandObject(row));
}));

// Bulk overwrite: the commands become exactly these (discord.js's commands.set()).
router.put(COMMANDS, auth, commandBucket, ownCommands, route(async (req, res) => {
  const rows = await commands.overwriteCommands(req.bot.id, req.commandGuildId, req.body);
  res.json(rows.map(commands.commandObject));
}));

// Per-command permission overrides (a guild's Integrations settings in Discord) aren't in
// Voicaw: none are listed. (Before /:commandId, which would take "permissions".)
router.get('/applications/:appId/guilds/:guildId/commands/permissions', auth, ownCommands, (req, res) => res.json([]));

router.get(COMMAND, auth, ownCommands, route(async (req, res) => {
  res.json(commands.commandObject(await commandOr404(req)));
}));

router.patch(COMMAND, auth, commandBucket, ownCommands, route(async (req, res) => {
  const row = await commandOr404(req);
  const base = commands.commandObject(row);
  const cleaned = commands.cleanCommand(req.body, { ...base, default_member_permissions: base.default_member_permissions });
  res.json(commands.commandObject(await commands.updateCommand(row, cleaned)));
}));

router.delete(COMMAND, auth, commandBucket, ownCommands, route(async (req, res) => {
  await commands.deleteCommand(await commandOr404(req));
  res.status(204).end();
}));


// ---- Interactions (interactions.js) ----

// The interaction of the URL's id and token, before anything else (its body is only read and
// limited per application once it's known to be real).
async function byInteraction(req, res, next) {
  const row = await interactions.findInteraction(req.params.interactionId, req.params.token);
  if (!row || row.expired) return fail(res, 404, 10062, 'Unknown interaction');
  req.interaction = row;
  next();
}

// The bot's answer to an interaction, with its token (no bot token, as in Discord), within 3
// seconds. `?with_response=true` answers with what it made.
router.post('/interactions/:interactionId/:token/callback', byInteraction, limit('callback', 20, 1000), webhooks.parseBody, route(async (req, res) => {
  const row = req.interaction;
  const result = await interactions.callback(row, req);
  if (!['true', '1'].includes(String(req.query.with_response).toLowerCase())) return res.status(204).end();
  const message = result.message ? await D.messageObjects([result.message], { botId: row.application_id }) : [];
  res.json({
    interaction: {
      id: String(row.id),
      type: row.type,
      activity_instance_id: null,
      response_message_id: result.message ? String(result.message.id) : null,
      response_message_loading: Boolean(result.message && result.message.flags & (1 << 7)),
      response_message_ephemeral: Boolean(result.message?.ephemeral),
    },
    resource: { type: Number(row.response_type), ...(message[0] ? { message: message[0] } : {}) },
  });
}));

// Follow-ups and the reply, on the interaction's webhook (/webhooks/<app id>/<interaction
// token>), for 15 minutes. Anything else on /webhooks/ is a real webhook (routes/webhooks.js).
async function byInteractionToken(req, res, next) {
  if (!String(req.params.token).startsWith(interactions.TOKEN_PREFIX)) return next('route');
  const row = await interactions.interactionByToken(D.ourId(req.params.appId) ?? -1, req.params.token);
  if (!row) return fail(res, 404, 10015, 'Unknown Webhook');
  if (row.expired) return fail(res, 401, 50027, 'Invalid Webhook Token');
  req.interaction = row;
  next();
}

const INTERACTION_HOOK = '/webhooks/:appId/:token';

// A follow-up (needs the interaction answered first). After a "thinking…" reply, the first
// follow-up becomes that reply, as in Discord.
router.post(INTERACTION_HOOK, byInteractionToken, limit('followup', 5, 2000), webhooks.parseBody, route(async (req, res) => {
  const row = req.interaction;
  if (row.response_type == null) return fail(res, 404, 10015, 'Unknown Webhook');
  const original = row.response_message_id && await interactions.interactionMessage(row, '@original').catch(() => null);
  const loading = original && (original.ephemeral ? original.ephemeral.message.flags & (1 << 7) : (await db.get('SELECT flags FROM guild_messages WHERE id = ?', [original.id]))?.flags & (1 << 7));
  const message = loading
    ? await interactions.editInteractionMessage(row, '@original', req)
    : await interactions.postMessage(row, await readBody(() => botMessages.readNewMessage(req, { allowEphemeral: true })), { followup: true });
  res.json((await D.messageObjects([message], { botId: row.application_id }))[0]);
}));

router.get(`${INTERACTION_HOOK}/messages/:messageId`, byInteractionToken, route(async (req, res) => {
  const found = await interactions.interactionMessage(req.interaction, req.params.messageId);
  res.json(await interactions.messageForBot(req.interaction, found));
}));

router.patch(`${INTERACTION_HOOK}/messages/:messageId`, byInteractionToken, limit('followup-edit', 5, 2000), webhooks.parseBody, route(async (req, res) => {
  const message = await interactions.editInteractionMessage(req.interaction, req.params.messageId, req);
  res.json((await D.messageObjects([message], { botId: req.interaction.application_id }))[0]);
}));

router.delete(`${INTERACTION_HOOK}/messages/:messageId`, byInteractionToken, route(async (req, res) => {
  await interactions.deleteInteractionMessage(req.interaction, req.params.messageId);
  res.status(204).end();
}));

// ---- Guilds ----

async function guildObject(guildId, { counts = false } = {}) {
  const guild = await db.get('SELECT id, name, owner, icon_version, created_at, vanity_code, join_log_channel_id FROM guilds WHERE id = ?', [guildId]);
  const roles = await db.all('SELECT * FROM guild_roles WHERE guild_id = ? ORDER BY position, id', [guildId]);
  const emojis = await db.all('SELECT id, name, animated, available FROM guild_emojis WHERE guild_id = ? AND available = 1 ORDER BY id', [guildId]);
  const object = D.guildObject(guild, { roles, emojis });
  if (counts) {
    const memberIds = (await db.all('SELECT user_id FROM guild_members WHERE guild_id = ?', [guildId])).map((r) => r.user_id);
    object.approximate_member_count = memberIds.length;
    object.approximate_presence_count = memberIds.filter((id) => getStatus(id) !== 'offline').length;
  }
  return object;
}

router.get('/guilds/:guildId', auth, inGuild, route(async (req, res) => {
  res.json(await guildObject(req.member.guild.id, { counts: ['true', '1'].includes(String(req.query.with_counts)) }));
}));

// The guild's channels the bot can see, and their categories.
async function guildChannels(guildId, botId) {
  const layout = await getGuildLayout(guildId, botId);
  const overrides = await getOverrides({ guildId });
  const everyone = await everyoneRoleId(guildId);
  const rows = await db.all("SELECT * FROM guild_channels WHERE guild_id = ? AND type IN ('text', 'voice', 'list', 'doc')", [guildId]);
  const visible = new Set(layout.channels.map((c) => c.id));
  const channels = [];
  for (const row of rows) {
    if (!visible.has(row.id)) continue;
    channels.push(D.channelObject(row, {
      everyoneRoleId: everyone,
      overrides: overrides.get(row.id) ?? [],
      lastMessageId: await lastMessageId(row.id),
    }));
  }
  const categoryOverrides = await categoryPerms.guildCategoryOverrides(guildId);
  const categories = layout.categories.map((c) => D.categoryObject(c, guildId, { everyoneRoleId: everyone, overrides: categoryOverrides.get(c.id) ?? [] }));
  return [...categories, ...channels];
}

router.get('/guilds/:guildId/channels', auth, inGuild, route(async (req, res) => {
  res.json(await guildChannels(req.member.guild.id, req.bot.id));
}));

// A voice channel's `bitrate`, `user_limit` and `rtc_region` (a voice region's id as a string,
// null: Automatic) from a Discord body, as guildActions.updateChannel and createChannel take them.
function voiceFields(body) {
  const out = {};
  if (body.bitrate !== undefined) out.bitrate = body.bitrate;
  if (body.user_limit !== undefined) out.userLimit = body.user_limit;
  if (body.rtc_region !== undefined) out.rtcRegion = body.rtc_region === null ? null : Number(body.rtc_region);
  return out;
}

// Text (0) or voice (2) channels; `parent_id` a category; `permission_overwrites` set after.
router.post('/guilds/:guildId/channels', auth, limit('channel-create', 5, 5000), inGuild, route(async (req, res) => {
  const body = req.body ?? {};
  const type = { 0: 'text', 2: 'voice' }[body.type ?? 0];
  if (!type) throw new webhooks.FormError(['type'], 'Only text (0) and voice (2) channels can be made on Voicaw.', 'BASE_TYPE_CHOICES');
  const categoryId = body.parent_id != null ? D.ourId(body.parent_id, 'category') : null;
  if (body.parent_id != null && categoryId == null) throw new webhooks.FormError(['parent_id'], 'Unknown category.', 'CHANNEL_PARENT_INVALID');
  const id = await guildActions.createChannel(req.member, {
    name: body.name, type, topic: body.topic ?? null, categoryId, nsfw: Boolean(body.nsfw), ...voiceFields(body),
  });
  await applyOverwrites(req, id, body.permission_overwrites);
  const channel = await db.get('SELECT * FROM guild_channels WHERE id = ?', [id]);
  res.status(201).json(await channelOf(channel));
}));

// Discord's permission_overwrites ([{ id, type: 0 role / 1 member, allow, deny }]) on channel `channelId`.
async function applyOverwrites(req, channelId, overwrites) {
  if (!Array.isArray(overwrites)) return;
  for (const o of overwrites) await setOverwrite(req, channelId, o.id, o);
}

async function setOverwrite(req, channelId, targetId, { type, allow = '0', deny = '0' }) {
  const access = await getChannelAccess(channelId, req.bot.id);
  const guildId = access.channel.guild_id;
  const isRole = Number(type) === 0 || type === 'role';
  const target = isRole ? await D.roleIdFromDiscord(guildId, targetId) : D.ourId(targetId);
  if (target == null) throw new ActionError(404, isRole ? 'Unknown Role' : 'Unknown Member', isRole ? 10011 : 10007);
  let bits;
  try {
    bits = { allow: D.fromDiscordPermissions(allow ?? '0') & CHANNEL_PERMISSIONS, deny: D.fromDiscordPermissions(deny ?? '0') & CHANNEL_PERMISSIONS };
  } catch {
    throw new webhooks.FormError(['allow'], 'Invalid permissions.', 'BASE_TYPE_INVALID');
  }
  await roleActions.setOverride(access.member, access.channel, access.permissions, isRole ? 'role' : 'member', target, bits);
}

router.get('/guilds/:guildId/roles', auth, inGuild, route(async (req, res) => {
  res.json(req.member.allRoles.slice().reverse().map((r) => D.roleObject(r, req.member.guild.id)));
}));

router.get('/guilds/:guildId/roles/:roleId', auth, inGuild, route(async (req, res) => {
  const roleId = await D.roleIdFromDiscord(req.member.guild.id, req.params.roleId);
  const role = req.member.allRoles.find((r) => r.id === roleId);
  if (!role) return fail(res, 404, 10011, 'Unknown Role');
  res.json(D.roleObject(role, req.member.guild.id));
}));

// Discord's role fields as the app's.
function roleBody(body) {
  const out = {};
  if (body.name !== undefined) out.name = body.name;
  if (body.color !== undefined) out.color = body.color || null;
  if (body.colors?.primary_color !== undefined) out.color = body.colors.primary_color || null;
  if (body.hoist !== undefined) out.hoist = Boolean(body.hoist);
  if (body.mentionable !== undefined) out.mentionable = Boolean(body.mentionable);
  if (body.permissions !== undefined && body.permissions !== null) {
    try {
      out.permissions = D.fromDiscordPermissions(body.permissions);
    } catch {
      throw new webhooks.FormError(['permissions'], 'Invalid permissions.', 'BASE_TYPE_INVALID');
    }
  }
  return out;
}

router.post('/guilds/:guildId/roles', auth, limit('role-create', 5, 5000), inGuild, route(async (req, res) => {
  const role = await roleActions.createRole(req.member, roleBody(req.body ?? {}));
  res.json(D.roleObject(role, req.member.guild.id));
}));

// New positions for some roles ([{ id, position }]); the rest keep their order around them.
// Answers with every role.
router.patch('/guilds/:guildId/roles', auth, limit('role-order', 5, 5000), inGuild, route(async (req, res) => {
  const guildId = req.member.guild.id;
  if (!Array.isArray(req.body)) throw new webhooks.FormError(['_'], 'Must be an array.', 'BASE_TYPE_ARRAY');
  const roles = req.member.allRoles.filter((r) => !r.is_everyone).map((r) => ({ id: r.id, position: r.position }));
  for (const { id, position } of req.body) {
    if (String(id) === String(guildId)) continue; // @everyone stays at the bottom
    const roleId = await D.roleIdFromDiscord(guildId, id);
    const role = roles.find((r) => r.id === roleId);
    if (!role) throw new ActionError(404, 'Unknown Role', 10011);
    if (!Number.isInteger(position) || position < 1) throw new webhooks.FormError(['position'], 'Invalid position.', 'NUMBER_TYPE_MIN');
    role.position = position + 0.5; // ahead of a role already at that position (it moved there)
  }
  roles.sort((a, b) => b.position - a.position);
  await roleActions.reorderRoles(req.member, roles.map((r) => r.id));
  const fresh = await require('../guilds').getRoles(guildId);
  res.json(fresh.slice().reverse().map((r) => D.roleObject(r, guildId)));
}));

router.patch('/guilds/:guildId/roles/:roleId', auth, limit('role-update', 5, 5000), inGuild, route(async (req, res) => {
  const roleId = await D.roleIdFromDiscord(req.member.guild.id, req.params.roleId);
  if (roleId == null) return fail(res, 404, 10011, 'Unknown Role');
  const role = await roleActions.updateRole(req.member, roleId, roleBody(req.body ?? {}));
  res.json(D.roleObject(role, req.member.guild.id));
}));

router.delete('/guilds/:guildId/roles/:roleId', auth, inGuild, route(async (req, res) => {
  const roleId = await D.roleIdFromDiscord(req.member.guild.id, req.params.roleId);
  if (roleId == null) return fail(res, 404, 10011, 'Unknown Role');
  await roleActions.deleteRole(req.member, roleId);
  res.status(204).end();
}));

router.get('/guilds/:guildId/emojis', auth, inGuild, route(async (req, res) => {
  const emojis = await db.all('SELECT id, name, animated, available FROM guild_emojis WHERE guild_id = ? AND available = 1 ORDER BY id', [req.member.guild.id]);
  res.json(emojis.map(D.emojiObject));
}));

router.get('/guilds/:guildId/emojis/:emojiId', auth, inGuild, route(async (req, res) => {
  const emoji = await db.get('SELECT id, name, animated, available FROM guild_emojis WHERE guild_id = ? AND id = ? AND available = 1', [req.member.guild.id, D.ourId(req.params.emojiId)]);
  if (!emoji) return fail(res, 404, 10014, 'Unknown Emoji');
  res.json(D.emojiObject(emoji));
}));

// ---- Soundboard (soundboard.js) ----

// Discord's emoji_id / emoji_name as our emoji: a custom one of any guild the bot is in, or Unicode.
async function soundEmoji(body) {
  if (body.emoji_id != null) {
    const emoji = await db.get(
      `SELECT e.id, e.name FROM guild_emojis e JOIN guild_members gm ON gm.guild_id = e.guild_id AND gm.user_id = ?
       WHERE e.id = ? AND e.available = 1`,
      [body.botId, D.ourId(body.emoji_id)]
    );
    if (!emoji) throw new webhooks.FormError(['emoji_id'], 'Unknown emoji', 'BASE_TYPE_INVALID');
    return `<:${emoji.name}:${emoji.id}>`;
  }
  return body.emoji_name ?? null;
}

async function soundObjectOf(sound) {
  return D.soundObject(sound, await userRow(sound.creator_id));
}

// No sounds of our own: only guilds'.
router.get('/soundboard-default-sounds', auth, (req, res) => res.json([]));

router.get('/guilds/:guildId/soundboard-sounds', auth, inGuild, route(async (req, res) => {
  const { sounds } = await soundboard.listSounds(req.member.guild.id, req.bot.id);
  res.json({ items: await Promise.all(sounds.map(soundObjectOf)) });
}));

// req.sound: :soundId, a sound of req.member's guild.
async function inSound(req, res, next) {
  const sound = await soundboard.findSound(req.member.guild.id, D.ourId(req.params.soundId));
  if (!sound?.available) return fail(res, 404, 10097, 'Unknown Soundboard Sound');
  req.sound = sound;
  next();
}

router.get('/guilds/:guildId/soundboard-sounds/:soundId', auth, inGuild, inSound, route(async (req, res) => {
  res.json(await soundObjectOf(req.sound));
}));

// { name, sound (a data URI of an MP3, Ogg or WAV), volume?, emoji_id?, emoji_name? }
router.post('/guilds/:guildId/soundboard-sounds', auth, limit('sound-create', 5, 5000), inGuild, route(async (req, res) => {
  const body = req.body ?? {};
  const sound = await soundboard.createSoundFromData(req.member.guild.id, req.bot.id, {
    name: body.name, volume: body.volume, emoji: await soundEmoji({ ...body, botId: req.bot.id }), data: body.sound,
  });
  res.status(201).json(await soundObjectOf(sound));
}));

router.patch('/guilds/:guildId/soundboard-sounds/:soundId', auth, limit('sound-update', 5, 5000), inGuild, inSound, route(async (req, res) => {
  const body = req.body ?? {};
  const emojiSent = body.emoji_id !== undefined || body.emoji_name !== undefined;
  const sound = await soundboard.updateSound(req.member.guild.id, req.bot.id, req.sound.id, {
    name: body.name, volume: body.volume, emoji: emojiSent ? await soundEmoji({ ...body, botId: req.bot.id }) : undefined,
  });
  res.json(await soundObjectOf(sound));
}));

router.delete('/guilds/:guildId/soundboard-sounds/:soundId', auth, limit('sound-delete', 5, 5000), inGuild, inSound, route(async (req, res) => {
  await soundboard.deleteSound(req.member.guild.id, req.bot.id, req.sound.id);
  res.status(204).end();
}));

// Plays a sound in the voice channel the bot is in: { sound_id, source_guild_id? } (a sound of
// any guild the bot is in; source_guild_id, when sent, must be its guild).
router.post('/channels/:channelId/send-soundboard-sound', auth, inChannel, route(async (req, res) => {
  if (req.category || req.access.channel.type !== 'voice') throw new ActionError(400, 'Cannot execute action on this channel type', 50024);
  const source = req.body?.source_guild_id;
  await soundboard.playSound(req.bot.id, req.access.channel.id, D.ourId(req.body?.sound_id), {
    sourceGuildId: source == null ? null : D.ourId(source),
  });
  res.status(204).end();
}));

// ---- Members ----

router.get('/guilds/:guildId/members', auth, inGuild, route(async (req, res) => {
  const max = Math.min(Math.max(Number(req.query.limit) || 1, 1), 1000);
  res.json(await D.guildMembers(req.member.guild.id, { limit: max, after: D.ourId(req.query.after) ?? 0 }));
}));

router.get('/guilds/:guildId/members/search', auth, inGuild, route(async (req, res) => {
  if (typeof req.query.query !== 'string') throw new webhooks.FormError(['query'], 'This field is required', 'BASE_TYPE_REQUIRED');
  const max = Math.min(Math.max(Number(req.query.limit) || 1, 1), 1000);
  res.json(await D.guildMembers(req.member.guild.id, { query: req.query.query, limit: max }));
}));

async function memberOr404(guildId, userId) {
  const [member] = userId == null ? [] : await D.guildMembers(guildId, { userIds: [userId] });
  if (!member) throw new ActionError(404, 'Unknown Member', 10007);
  return member;
}

router.get('/guilds/:guildId/members/:userId', auth, inGuild, route(async (req, res) => {
  const userId = req.params.userId === '@me' ? req.bot.id : D.ourId(req.params.userId);
  res.json(await memberOr404(req.member.guild.id, userId));
}));

// Only `roles` can change: nicknames, server mute and deafen, moving and timeouts aren't in Voicaw.
async function modifyMember(req, res) {
  const userId = req.params.userId === '@me' ? req.bot.id : D.ourId(req.params.userId);
  const guildId = req.member.guild.id;
  const target = await memberOr404(guildId, userId);
  const body = req.body ?? {};
  for (const field of ['nick', 'mute', 'deaf', 'communication_disabled_until']) {
    if (body[field] !== undefined && body[field] !== null) {
      throw new webhooks.FormError([field], `${field} isn't supported on Voicaw.`, 'BASE_TYPE_INVALID');
    }
  }
  if (body.roles !== undefined) {
    if (!Array.isArray(body.roles)) throw new webhooks.FormError(['roles'], 'Must be an array.', 'BASE_TYPE_ARRAY');
    const roleIds = [];
    for (const raw of body.roles) {
      const roleId = await D.roleIdFromDiscord(guildId, raw);
      if (roleId == null || String(raw) === String(guildId)) throw new ActionError(404, 'Unknown Role', 10011);
      roleIds.push(roleId);
    }
    // The bot's own role stays (it can't be given or taken), whether it's listed or not.
    const botRoles = target.roles.map(Number).filter((id) => req.member.allRoles.some((r) => r.id === id && r.bot_id));
    await roleActions.setMemberRoles(req.member, userId, [...new Set([...roleIds, ...botRoles])]);
  }
  // Discord's move (a voice channel's id) or disconnect (null): Administrator here, as there's
  // no Move Members bit (voice.js moveMember).
  if (body.channel_id !== undefined) {
    const voice = require('../voice');
    if (body.channel_id === null) await voice.disconnectMember(req.member, userId);
    else await voice.moveMember(req.member, userId, D.ourId(body.channel_id));
  }
  res.json(await memberOr404(guildId, userId));
}

router.patch('/guilds/:guildId/members/:userId', auth, limit('member-update', 10, 10000), inGuild, route(modifyMember));

async function changeMemberRole(req, res, add) {
  const guildId = req.member.guild.id;
  const userId = D.ourId(req.params.userId);
  const target = await memberOr404(guildId, userId);
  const roleId = await D.roleIdFromDiscord(guildId, req.params.roleId);
  if (roleId == null || String(req.params.roleId) === String(guildId)) return fail(res, 404, 10011, 'Unknown Role');
  const current = target.roles.map(Number);
  const next = add ? [...new Set([...current, roleId])] : current.filter((id) => id !== roleId);
  if (next.length !== current.length) await roleActions.setMemberRoles(req.member, userId, next);
  res.status(204).end();
}

router.put('/guilds/:guildId/members/:userId/roles/:roleId', auth, limit('member-role', 10, 10000), inGuild, route((req, res) => changeMemberRole(req, res, true)));
router.delete('/guilds/:guildId/members/:userId/roles/:roleId', auth, limit('member-role', 10, 10000), inGuild, route((req, res) => changeMemberRole(req, res, false)));

router.delete('/guilds/:guildId/members/:userId', auth, limit('member-kick', 5, 5000), inGuild, route(async (req, res) => {
  await guildActions.kickMember(req.member, D.ourId(req.params.userId));
  res.status(204).end();
}));

// ---- Bans ----

async function banObjects(guildId, where = '', params = []) {
  const rows = await db.all(
    `SELECT ${D.USER_COLUMNS} FROM guild_bans b JOIN users u ON u.id = b.user_id WHERE b.guild_id = ? ${where} ORDER BY b.user_id`,
    [guildId, ...params]
  );
  return rows.map((u) => ({ reason: null, user: D.userObject(u) }));
}

router.get('/guilds/:guildId/bans', auth, inGuild, route(async (req, res) => {
  requirePermission(req.member.permissions, PERMISSIONS.BAN_MEMBERS);
  res.json(await banObjects(req.member.guild.id));
}));

router.get('/guilds/:guildId/bans/:userId', auth, inGuild, route(async (req, res) => {
  requirePermission(req.member.permissions, PERMISSIONS.BAN_MEMBERS);
  const [ban] = await banObjects(req.member.guild.id, 'AND b.user_id = ?', [D.ourId(req.params.userId)]);
  if (!ban) return fail(res, 404, 10026, 'Unknown Ban');
  res.json(ban);
}));

router.put('/guilds/:guildId/bans/:userId', auth, limit('ban', 5, 5000), inGuild, route(async (req, res) => {
  await guildActions.banMember(req.member, D.ourId(req.params.userId));
  res.status(204).end();
}));

router.delete('/guilds/:guildId/bans/:userId', auth, limit('ban', 5, 5000), inGuild, route(async (req, res) => {
  if (!(await guildActions.unbanMember(req.member, D.ourId(req.params.userId)))) return fail(res, 404, 10026, 'Unknown Ban');
  res.status(204).end();
}));

// ---- Voice (voice.js) ----

// Discord's voice regions: Voicaw's (voiceRegions.js), their ids as strings. `optimal`: the
// default one (where Automatic goes).
const regionObjects = () => require('../voiceRegions').listPublic()
  .map((r) => ({ id: String(r.id), name: r.name, optimal: r.default, deprecated: false, custom: false }));
router.get('/voice/regions', auth, route(async (req, res) => res.json(regionObjects())));
router.get('/guilds/:guildId/regions', auth, inGuild, route(async (req, res) => res.json(regionObjects())));

// Voicaw's own, not Discord's: a voice channel's audio is a LiveKit room, and a bot joins it
// with LiveKit's SDKs and the token this gives (Discord's voice protocol isn't spoken here).
// Speak lets it send audio, Listen lets it hear the others; LiveKit enforces both, live.
// Joining another channel leaves the first. Body: { self_mute, self_deaf } (optional).
router.post('/channels/:channelId/voice', auth, limit('voice-join', 5, 10000), inChannel, route(async (req, res) => {
  const voice = require('../voice');
  if (req.category || req.access.channel.type !== 'voice') throw new ActionError(400, 'Cannot execute action on this channel type', 50024);
  if (!require('../voiceRegions').available()) throw new ActionError(503, "Voice isn't available on this server", 0);
  const access = await voice.voiceAccess(req.access.channel.id, req.bot.id);
  if (!access) throw missingPermissions();
  const user = await userRow(req.bot.id);
  const { url, token } = await voice.joinToken({
    channel: access.channel,
    userId: req.bot.id,
    username: user.display_name || user.username,
    permissions: access.permissions,
    selfMute: Boolean(req.body?.self_mute),
    selfDeaf: Boolean(req.body?.self_deaf),
    isBot: true,
  });
  res.json({
    url,
    token,
    room: voice.roomName(access.channel.id),
    identity: String(req.bot.id),
    expires_in: 600,
    speak: has(access.permissions, PERMISSIONS.SPEAK),
    listen: has(access.permissions, PERMISSIONS.LISTEN),
  });
}));

// The bot's voice state in this guild (or someone else's), as Discord's GET voice-states.
router.get('/guilds/:guildId/voice-states/:userId', auth, inGuild, route(async (req, res) => {
  const voice = require('../voice');
  const userId = req.params.userId === '@me' ? req.bot.id : D.ourId(req.params.userId);
  const state = voice.states.get(userId);
  if (!state || state.guildId !== req.member.guild.id) return fail(res, 404, 10065, 'Unknown Voice State');
  const access = await getChannelAccess(state.channelId, req.bot.id);
  if (!access || !has(access.permissions, PERMISSIONS.VIEW_CHANNEL)) return fail(res, 404, 10065, 'Unknown Voice State');
  const [member] = await D.guildMembers(state.guildId, { userIds: [userId] });
  const [publicState] = voice.membersOf(state.channelId).filter((s) => s.user_id === userId);
  res.json(D.voiceStateObject({ guildId: state.guildId, channelId: state.channelId, userId, state: publicState, member }));
}));

// The bot's own mute and deafen ({ self_mute, self_deaf }), shown to everyone like a person's.
// `channel_id: null` leaves its voice channel.
router.patch('/guilds/:guildId/voice-states/@me', auth, limit('voice-state', 5, 5000), inGuild, route(async (req, res) => {
  const voice = require('../voice');
  const state = voice.states.get(req.bot.id);
  if (!state || state.guildId !== req.member.guild.id) return fail(res, 404, 10065, 'Unknown Voice State');
  const body = req.body ?? {};
  if (body.channel_id === null) {
    await voice.disconnect(req.bot.id);
    return res.status(204).end();
  }
  await voice.setSelfState(req.bot.id, {
    selfMute: body.self_mute !== undefined ? Boolean(body.self_mute) : state.selfMute,
    selfDeaf: body.self_deaf !== undefined ? Boolean(body.self_deaf) : state.selfDeaf,
  });
  res.status(204).end();
}));

// Leaves its voice channel in this guild.
router.delete('/guilds/:guildId/voice-states/@me', auth, inGuild, route(async (req, res) => {
  const voice = require('../voice');
  const state = voice.states.get(req.bot.id);
  if (state && state.guildId === req.member.guild.id) await voice.disconnect(req.bot.id);
  res.status(204).end();
}));

// ---- Invites ----

async function inviteObject(invite, channel) {
  const guild = await db.get('SELECT id, name, icon_version FROM guilds WHERE id = ?', [invite.guild_id]);
  const inviter = await userRow(invite.creator_id);
  return {
    type: 0,
    code: invite.code,
    guild: { id: String(guild.id), name: guild.name, icon: guild.icon_version > 0 ? `v${guild.icon_version}` : null, features: [] },
    channel: channel ? { id: String(channel.id), name: channel.name, type: D.CHANNEL_TYPES[channel.type] } : null,
    inviter: inviter ? D.userObject(inviter) : null,
    max_age: invite.expires_at ? invite.expires_at - invite.created_at : 0,
    max_uses: invite.max_uses ?? 0,
    uses: invite.uses,
    temporary: false,
    created_at: D.iso(invite.created_at),
    expires_at: invite.expires_at ? D.iso(invite.expires_at) : null,
  };
}

router.get('/guilds/:guildId/invites', auth, inGuild, route(async (req, res) => {
  requirePermission(req.member.permissions, PERMISSIONS.MANAGE_GUILD);
  const invites = await db.all(
    `${guildActions.INVITE_SELECT} WHERE i.guild_id = ? AND ${guildActions.INVITE_VALID} ORDER BY i.created_at DESC`,
    [req.member.guild.id]
  );
  res.json(await Promise.all(invites.map((i) => inviteObject(i, null))));
}));

// The guild's vanity invite (set by its owner in the app), as Discord's: `{ code, uses }`.
router.get('/guilds/:guildId/vanity-url', auth, inGuild, route(async (req, res) => {
  requirePermission(req.member.permissions, PERMISSIONS.MANAGE_GUILD);
  res.json(await guildActions.vanityOf(req.member.guild.id));
}));

// Voicaw's invites are to a guild, not a channel; the channel is only echoed back.
router.post('/channels/:channelId/invites', auth, limit('invite', 5, 5000), inChannel, route(async (req, res) => {
  if (req.category) throw new ActionError(400, 'Cannot execute action on this channel type', 50024);
  const maxAge = req.body?.max_age ?? 86400;
  const maxUses = req.body?.max_uses ?? 0;
  // Like Discord: an unused one just like it is given back unless `unique`.
  const invite = await guildActions.createInvite(req.member, { maxAge: Number(maxAge), maxUses: Number(maxUses), unique: req.body?.unique === true });
  res.json(await inviteObject(invite, req.access.channel));
}));

// The document whose replies a message route in a document channel works with (`raw`, the
// bot's `document_id`): its id, or null in any other channel (where `document_id` is ignored).
async function replyDocument(req, raw) {
  const { channel } = req.access;
  if (channel.type !== 'doc') return null;
  if (raw == null || raw === '') {
    throw new webhooks.FormError(['document_id'], 'Messages in a document channel need document_id.', 'BASE_TYPE_REQUIRED');
  }
  const documentId = D.ourId(raw);
  const document = documentId != null && await db.get('SELECT id FROM guild_documents WHERE id = ? AND channel_id = ?', [documentId, channel.id]);
  if (!document) throw new ActionError(404, 'Unknown Document', 10000);
  return document.id;
}

// ---- Channels ----

router.get('/channels/:channelId', auth, inChannel, route(async (req, res) => {
  if (req.category) return res.json(await categoryOf(req.category));
  res.json(await channelOf(req.access.channel));
}));

// List and document channels are made, changed and deleted in the app only (decided 2026-12-09):
// bots work with their tasks and documents.
function refuseList(req) {
  const type = req.access?.channel.type;
  if (type === 'list') throw new ActionError(400, "List channels can't be changed through the bot API", 50024);
  if (type === 'doc') throw new ActionError(400, "Document channels can't be changed through the bot API", 50024);
}

// A category as Discord's channel object, with its overwrites (categoryOverrides.js).
async function categoryOf(category) {
  return D.categoryObject(category, category.guild_id, {
    everyoneRoleId: await everyoneRoleId(category.guild_id),
    overrides: await categoryPerms.categoryOverrides(category.id),
  });
}

// Threads: `name`, `archived`. Channels: `name`, `topic`, `nsfw`, `parent_id` (with
// `lock_permissions`: true takes the category's overwrites, false keeps its own; left out, a
// synced channel takes the new category's), and voice channels' `bitrate`, `user_limit`, `rtc_region`.
router.patch('/channels/:channelId', auth, limit('channel-update', 5, 10000), inChannel, route(async (req, res) => {
  if (req.category) throw new ActionError(400, "Categories can't be changed through the bot API yet", 50024);
  refuseList(req);
  const { channel, permissions, member } = req.access;
  const body = req.body ?? {};
  if (channel.type === 'thread') {
    const thread = await threads.getThread(channel.id);
    await threadActions.updateThread({ thread, channel, permissions, userId: req.bot.id }, { name: body.name, archived: body.archived });
  } else {
    const changes = voiceFields(body);
    if (body.name !== undefined) changes.name = body.name;
    if (body.topic !== undefined) changes.topic = body.topic;
    if (body.nsfw !== undefined) changes.nsfw = Boolean(body.nsfw);
    if (body.parent_id !== undefined) {
      changes.categoryId = body.parent_id === null ? null : D.ourId(body.parent_id, 'category');
      if (changes.categoryId === undefined || (body.parent_id !== null && changes.categoryId == null)) {
        throw new webhooks.FormError(['parent_id'], 'Unknown category.', 'CHANNEL_PARENT_INVALID');
      }
    }
    if (body.lock_permissions !== undefined && body.lock_permissions !== null) changes.lockPermissions = Boolean(body.lock_permissions);
    // Manage Channels counts in the channel (overrides), as in Discord.
    await guildActions.updateChannel({ ...member, permissions }, channel, changes);
    await applyOverwrites(req, channel.id, body.permission_overwrites);
  }
  res.json(await channelOf(channel));
}));

router.delete('/channels/:channelId', auth, limit('channel-delete', 5, 10000), inChannel, route(async (req, res) => {
  if (req.category) throw new ActionError(400, "Categories can't be deleted through the bot API yet", 50024);
  refuseList(req);
  const { channel, permissions, member } = req.access;
  const object = await channelOf(channel);
  if (channel.type === 'thread') {
    await threadActions.deleteThread({ thread: await threads.getThread(channel.id), permissions, userId: req.bot.id });
  } else {
    await guildActions.deleteChannel({ ...member, permissions }, channel);
  }
  res.json(object);
}));

// A category's overwrite (categoryOverrides.js): the same change goes to its synced channels.
async function setCategoryOverwrite(req, targetId, { type, allow = '0', deny = '0' }) {
  const { category, member } = req;
  const isRole = Number(type) === 0 || type === 'role';
  const target = isRole ? await D.roleIdFromDiscord(category.guild_id, targetId) : D.ourId(targetId);
  if (target == null) throw new ActionError(404, isRole ? 'Unknown Role' : 'Unknown Member', isRole ? 10011 : 10007);
  let bits;
  try {
    bits = { allow: D.fromDiscordPermissions(allow ?? '0') & CHANNEL_PERMISSIONS, deny: D.fromDiscordPermissions(deny ?? '0') & CHANNEL_PERMISSIONS };
  } catch {
    throw new webhooks.FormError(['allow'], 'Invalid permissions.', 'BASE_TYPE_INVALID');
  }
  const here = channelPermissions(member, req.bot.id, await categoryPerms.categoryOverrides(category.id));
  await roleActions.setCategoryOverride(member, category, here, isRole ? 'role' : 'member', target, bits);
}

router.put('/channels/:channelId/permissions/:overwriteId', auth, limit('overwrite', 10, 10000), inChannel, route(async (req, res) => {
  if (req.category) {
    await setCategoryOverwrite(req, req.params.overwriteId, req.body ?? {});
    return res.status(204).end();
  }
  if (req.access.channel.type === 'thread') throw new ActionError(400, 'Cannot execute action on this channel type', 50024);
  refuseList(req);
  await setOverwrite(req, req.access.channel.id, req.params.overwriteId, req.body ?? {});
  res.status(204).end();
}));

router.delete('/channels/:channelId/permissions/:overwriteId', auth, limit('overwrite', 10, 10000), inChannel, route(async (req, res) => {
  if (req.category) {
    const { category } = req;
    const rows = await categoryPerms.categoryOverrides(category.id);
    const roleId = await D.roleIdFromDiscord(category.guild_id, req.params.overwriteId);
    const userId = D.ourId(req.params.overwriteId);
    if (rows.some((o) => o.target_type === 'role' && o.target_id === roleId)) await setCategoryOverwrite(req, req.params.overwriteId, { type: 0 });
    else if (rows.some((o) => o.target_type === 'member' && o.target_id === userId)) await setCategoryOverwrite(req, req.params.overwriteId, { type: 1 });
    return res.status(204).end();
  }
  if (req.access.channel.type === 'thread') throw new ActionError(400, 'Cannot execute action on this channel type', 50024);
  refuseList(req);
  const { channel } = req.access;
  const guildId = channel.guild_id;
  const roleId = await D.roleIdFromDiscord(guildId, req.params.overwriteId);
  const userId = D.ourId(req.params.overwriteId);
  const role = roleId != null && await db.get("SELECT 1 FROM guild_channel_overrides WHERE channel_id = ? AND target_type = 'role' AND target_id = ?", [channel.id, roleId]);
  const member = await db.get("SELECT 1 FROM guild_channel_overrides WHERE channel_id = ? AND target_type = 'member' AND target_id = ?", [channel.id, userId]);
  if (role) await setOverwrite(req, channel.id, req.params.overwriteId, { type: 0 });
  else if (member) await setOverwrite(req, channel.id, req.params.overwriteId, { type: 1 });
  res.status(204).end();
}));

// "<bot> is typing…" for a few seconds, as people's.
router.post('/channels/:channelId/typing', auth, limit('typing', 5, 5000), inTextChannel, route(async (req, res) => {
  const { channel, permissions } = req.access;
  if (channel.type === 'doc') throw new ActionError(400, 'Cannot execute action on this channel type', 50024);
  requirePermission(permissions, PERMISSIONS.SEND_MESSAGES);
  const event = { type: 'typing', chatId: `channel-${channel.id}`, userId: req.bot.id };
  for (const userId of await getChannelViewers(channel)) if (userId !== req.bot.id) sendToUserSockets(userId, event);
  res.status(204).end();
}));

// ---- Messages ----

// Newest first, as Discord: `limit` (1–100, default 50), and `before`, `after` or `around`.
// In time order, (timestamp, id), as the app's (imported messages have old times and new ids;
// see routes/guildMessages.js). A cursor that isn't a message here compares by id. In a document
// channel, one document's replies (`document_id`, required there).
router.get('/channels/:channelId/messages', auth, limit('messages-get', 10, 1000), inTextChannel, route(async (req, res) => {
  const max = Math.min(Math.max(Number(req.query.limit) || 50, 1), 100);
  const channelId = req.access.channel.id;
  const documentId = await replyDocument(req, req.query.document_id);
  const select = (where, params, order, count) => db.all(
    `${messages.MESSAGE_SELECT} WHERE m.channel_id = ? AND m.document_id IS ? ${where}
     ORDER BY m.timestamp ${order}, m.id ${order} LIMIT ?`,
    [channelId, documentId, ...params, count]
  );
  // `AND <m before/after the cursor (or at it, `inclusive`)>` and its parameters.
  const relative = async (raw, op, inclusive = false) => {
    const id = D.ourId(raw) ?? 0;
    const idOp = inclusive ? `${op}=` : op;
    const at = await db.get('SELECT timestamp FROM guild_messages WHERE id = ? AND channel_id = ?', [id, channelId]);
    if (!at) return [`AND m.id ${idOp} ?`, [id]];
    return [`AND (m.timestamp ${op} ? OR (m.timestamp = ? AND m.id ${idOp} ?))`, [at.timestamp, at.timestamp, id]];
  };
  let rows;
  if (req.query.around != null) {
    // Discord's around includes the message itself.
    const older = await select(...await relative(req.query.around, '<', true), 'DESC', Math.ceil(max / 2));
    const newer = await select(...await relative(req.query.around, '>'), 'ASC', Math.floor(max / 2));
    rows = [...newer.reverse(), ...older];
  } else if (req.query.after != null) {
    rows = (await select(...await relative(req.query.after, '>'), 'ASC', max)).reverse();
  } else if (req.query.before != null) {
    rows = await select(...await relative(req.query.before, '<'), 'DESC', max);
  } else {
    rows = await select('', [], 'DESC', max);
  }
  res.json(await messageObjects(req, rows));
}));

// The pinned messages: Discord's newer form ({ items: [{ pinned_at, message }], has_more }).
router.get('/channels/:channelId/messages/pins', auth, inTextChannel, route(async (req, res) => {
  const max = Math.min(Math.max(Number(req.query.limit) || 50, 1), 50);
  const before = req.query.before ? Math.floor(new Date(req.query.before).getTime() / 1000) : null;
  const rows = await db.all(
    `${messages.MESSAGE_SELECT} WHERE m.channel_id = ? AND m.pinned_at IS NOT NULL ${before ? 'AND m.pinned_at < ?' : ''}
     ORDER BY m.pinned_at DESC, m.id DESC LIMIT ?`,
    [req.access.channel.id, ...(before ? [before] : []), max + 1]
  );
  const objects = await messageObjects(req, rows.slice(0, max));
  res.json({ items: objects.map((message, i) => ({ pinned_at: D.iso(rows[i].pinned_at), message })), has_more: rows.length > max });
}));

router.get('/channels/:channelId/pins', auth, inTextChannel, route(async (req, res) => {
  const rows = await db.all(
    `${messages.MESSAGE_SELECT} WHERE m.channel_id = ? AND m.pinned_at IS NOT NULL ORDER BY m.pinned_at DESC, m.id DESC`,
    [req.access.channel.id]
  );
  res.json(await messageObjects(req, rows));
}));

router.get('/channels/:channelId/messages/:messageId', auth, inTextChannel, inMessage, route(async (req, res) => {
  res.json(await loadMessage(req, req.message.id));
}));

// A new message or an edit, Discord's body (botMessages.js); an empty one is Discord's 50006.
async function readBody(fn) {
  try {
    return await fn();
  } catch (err) {
    if (err.empty) throw new ActionError(400, 'Cannot send an empty message', 50006);
    throw err;
  }
}

router.post('/channels/:channelId/messages', auth, limit('message-create', 5, 5000), webhooks.parseBody, inTextChannel, route(async (req, res) => {
  const { channel, permissions } = req.access;
  requirePermission(permissions, PERMISSIONS.SEND_MESSAGES);
  const { body: raw } = await webhooks.readBody(req);
  const reference = raw.message_reference;
  const referenced = reference?.message_id != null ? D.ourId(reference.message_id) : null;
  // In a document channel, a reply to one of its documents: `document_id`, or the document of
  // the message it answers (so a library's message.reply() works there).
  let documentRaw = raw.document_id;
  if (channel.type === 'doc' && documentRaw == null && referenced != null) {
    documentRaw = (await db.get('SELECT document_id FROM guild_messages WHERE id = ? AND channel_id = ?', [referenced, channel.id]))?.document_id;
  }
  const documentId = await replyDocument(req, documentRaw);
  // A reply, to a message in this same channel (and document; checked before any file is uploaded).
  let parentMessageId = null;
  if (reference != null && reference.message_id != null) {
    if (reference.type === 1) throw new webhooks.FormError(['message_reference', 'type'], "Forwarding isn't supported on Voicaw.", 'BASE_TYPE_CHOICES');
    const parentId = referenced;
    const parent = parentId != null && await db.get(
      'SELECT id FROM guild_messages WHERE id = ? AND channel_id = ? AND document_id IS ?',
      [parentId, channel.id, documentId]
    );
    if (parent) parentMessageId = parent.id;
    else if (reference.fail_if_not_exists !== false) {
      throw new webhooks.FormError(['message_reference'], 'Unknown message', 'MESSAGE_REFERENCE_UNKNOWN_MESSAGE');
    }
  }
  const built = await readBody(() => botMessages.readNewMessage(req));
  const message = await messages.createMessage({
    channel, permissions, senderId: req.bot.id, parentMessageId, documentId, ...built,
    silent: Boolean(built.flags & webhooks.FLAGS.SUPPRESS_NOTIFICATIONS),
  });
  const [object] = await D.messageObjects([message], { botId: req.bot.id });
  res.json({ ...object, ...(built.body.nonce != null ? { nonce: built.body.nonce } : {}) });
}));

// Only the bot's own messages: content, embeds, flags, components, attachments (those listed
// are kept, new files added), as for webhooks.
router.patch('/channels/:channelId/messages/:messageId', auth, limit('message-edit', 5, 5000), webhooks.parseBody, inTextChannel, inMessage, route(async (req, res) => {
  const old = req.message;
  if (old.sender_id !== req.bot.id || old.webhook_id) return fail(res, 403, 50005, 'Cannot edit a message authored by another user');
  if (old.system) return fail(res, 400, 50021, 'Cannot execute action on a system message');
  const { channel, permissions } = req.access;
  const edit = await readBody(() => botMessages.readEdit(req, old));
  const row = await botMessages.saveEdit(old.id, channel, req.bot.id, permissions, edit);
  res.json((await D.messageObjects([row], { botId: req.bot.id }))[0]);
}));

router.delete('/channels/:channelId/messages/:messageId', auth, limit('message-delete', 5, 1000), inTextChannel, inMessage, route(async (req, res) => {
  await messages.deleteMessage(req.message, req.access.channel, req.bot.id, req.access.permissions);
  res.status(204).end();
}));

// 2–100 message ids (Manage Messages).
router.post('/channels/:channelId/messages/bulk-delete', auth, limit('bulk-delete', 1, 1000), inTextChannel, route(async (req, res) => {
  const { channel, permissions } = req.access;
  requirePermission(permissions, PERMISSIONS.MANAGE_MESSAGES);
  const ids = req.body?.messages;
  if (!Array.isArray(ids) || ids.length < 2 || ids.length > 100) {
    throw new webhooks.FormError(['messages'], 'Must be between 2 and 100 in length.', 'BASE_TYPE_BAD_LENGTH');
  }
  for (const raw of new Set(ids.map(String))) {
    const message = await db.get(
      'SELECT id, channel_id, sender_id, content, timestamp, system, webhook_id, webhook_name FROM guild_messages WHERE id = ? AND channel_id = ?',
      [D.ourId(raw), channel.id]
    );
    if (message) await messages.deleteMessage(message, channel, req.bot.id, permissions);
  }
  res.status(204).end();
}));

// ---- Reactions ----

async function emojiFromUrl(req, { adding = false } = {}) {
  const emoji = await D.reactionText(req.params.emoji, adding ? { botId: req.bot.id } : {});
  if (!emoji) throw new ActionError(400, 'Unknown Emoji', 10014);
  return emoji;
}

const reactionRows = (messageId, where = '', params = []) => db.all(
  `SELECT r.id, r.message_id, r.user_id, r.emoji, m.content, m.timestamp FROM guild_reactions r
   JOIN guild_messages m ON m.id = r.message_id WHERE r.message_id = ? ${where} ORDER BY r.id`,
  [messageId, ...params]
);

router.put('/channels/:channelId/messages/:messageId/reactions/:emoji/@me', auth, limit('reaction', 4, 1000), inTextChannel, inMessage, route(async (req, res) => {
  const emoji = await emojiFromUrl(req, { adding: true });
  try {
    await messages.addReaction(req.message, req.access.channel, req.bot.id, req.access.permissions, emoji);
  } catch (err) {
    if (!(err instanceof ActionError && err.status === 409)) throw err; // already there: fine, as in Discord
  }
  res.status(204).end();
}));

// Removes reactions with `emoji` (all emoji if null) by `userId` (everyone's if null).
async function removeReactions(req, { emoji = null, userId = null }) {
  const where = [];
  const params = [];
  if (emoji) { where.push('AND r.emoji = ?'); params.push(emoji); }
  if (userId != null) { where.push('AND r.user_id = ?'); params.push(userId); }
  for (const reaction of await reactionRows(req.message.id, where.join(' '), params)) {
    await messages.removeReaction(reaction, req.access.channel);
  }
}

router.delete('/channels/:channelId/messages/:messageId/reactions/:emoji/@me', auth, limit('reaction', 4, 1000), inTextChannel, inMessage, route(async (req, res) => {
  await removeReactions(req, { emoji: await emojiFromUrl(req), userId: req.bot.id });
  res.status(204).end();
}));

router.delete('/channels/:channelId/messages/:messageId/reactions/:emoji/:userId', auth, limit('reaction', 4, 1000), inTextChannel, inMessage, route(async (req, res) => {
  const userId = D.ourId(req.params.userId);
  if (userId !== req.bot.id) requirePermission(req.access.permissions, PERMISSIONS.MANAGE_MESSAGES);
  await removeReactions(req, { emoji: await emojiFromUrl(req), userId });
  res.status(204).end();
}));

router.delete('/channels/:channelId/messages/:messageId/reactions/:emoji', auth, limit('reaction', 4, 1000), inTextChannel, inMessage, route(async (req, res) => {
  requirePermission(req.access.permissions, PERMISSIONS.MANAGE_MESSAGES);
  await removeReactions(req, { emoji: await emojiFromUrl(req) });
  res.status(204).end();
}));

router.delete('/channels/:channelId/messages/:messageId/reactions', auth, limit('reaction', 4, 1000), inTextChannel, inMessage, route(async (req, res) => {
  requirePermission(req.access.permissions, PERMISSIONS.MANAGE_MESSAGES);
  await removeReactions(req, {});
  res.status(204).end();
}));

// Who reacted with `emoji`: `limit` (1–100, default 25) users `after` a user id.
router.get('/channels/:channelId/messages/:messageId/reactions/:emoji', auth, inTextChannel, inMessage, route(async (req, res) => {
  const emoji = await emojiFromUrl(req);
  // A running poll's hidden votes are hidden from bots too (polls.js).
  if (isVote(emoji) && votesWithheld(req.message)) return res.json([]);
  const max = Math.min(Math.max(Number(req.query.limit) || 25, 1), 100);
  const rows = await db.all(
    `SELECT ${D.USER_COLUMNS} FROM guild_reactions r JOIN users u ON u.id = r.user_id
     WHERE r.message_id = ? AND r.emoji = ? AND r.user_id > ? ORDER BY r.user_id LIMIT ?`,
    [req.message.id, emoji, D.ourId(req.query.after) ?? 0, max]
  );
  res.json(rows.map(D.userObject));
}));

// ---- Pins ----

const pinRoute = (pinned) => route(async (req, res) => {
  await messages.setMessagePinned(req.message, req.access.channel, req.bot.id, req.access.permissions, pinned);
  res.status(204).end();
});

router.put(['/channels/:channelId/pins/:messageId', '/channels/:channelId/messages/pins/:messageId'], auth, limit('pin', 5, 5000), inTextChannel, inMessage, pinRoute(true));
router.delete(['/channels/:channelId/pins/:messageId', '/channels/:channelId/messages/pins/:messageId'], auth, limit('pin', 5, 5000), inTextChannel, inMessage, pinRoute(false));

// ---- Threads ----

async function startThread(req, res, messageId) {
  const { channel, permissions } = req.access;
  if (channel.type !== 'text') throw new ActionError(400, 'Cannot execute action on this channel type', 50024);
  const thread = await threadActions.startThread({ channel, permissions, userId: req.bot.id }, { name: req.body?.name, messageId });
  const row = await db.get('SELECT * FROM guild_channels WHERE id = ?', [thread.id]);
  res.status(201).json(await channelOf(row));
}

router.post('/channels/:channelId/messages/:messageId/threads', auth, limit('thread-create', 5, 5000), inTextChannel, inMessage, route((req, res) => startThread(req, res, req.message.id)));
router.post('/channels/:channelId/threads', auth, limit('thread-create', 5, 5000), inTextChannel, route((req, res) => startThread(req, res, null)));

async function threadMembership(req, res, joined) {
  if (req.access.channel.type !== 'thread') throw new ActionError(400, 'Cannot execute action on this channel type', 50024);
  await threadActions.setThreadMembership(req.access.channel.id, req.bot.id, joined);
  res.status(204).end();
}

router.put('/channels/:channelId/thread-members/@me', auth, inTextChannel, route((req, res) => threadMembership(req, res, true)));
router.delete('/channels/:channelId/thread-members/@me', auth, inTextChannel, route((req, res) => threadMembership(req, res, false)));

function threadMemberObject(threadId, row) {
  return { id: String(threadId), user_id: String(row.user_id), join_timestamp: D.iso(row.joined_at), flags: 0 };
}

router.get('/channels/:channelId/thread-members', auth, inTextChannel, route(async (req, res) => {
  if (req.access.channel.type !== 'thread') throw new ActionError(400, 'Cannot execute action on this channel type', 50024);
  const rows = await db.all('SELECT user_id, joined_at FROM guild_thread_members WHERE thread_id = ? ORDER BY user_id', [req.access.channel.id]);
  res.json(rows.map((r) => threadMemberObject(req.access.channel.id, r)));
}));

// A channel's archived threads.
router.get('/channels/:channelId/threads/archived/public', auth, inTextChannel, route(async (req, res) => {
  const all = await threads.channelThreads(req.access.channel.id, req.bot.id);
  const archived = all.filter((t) => t.archived);
  const objects = [];
  for (const thread of archived) objects.push(await channelOf({ ...thread, type: 'thread' }));
  res.json({ threads: objects, members: [], has_more: false });
}));

// The guild's active threads in channels the bot can see.
router.get('/guilds/:guildId/threads/active', auth, inGuild, route(async (req, res) => {
  const layout = await getGuildLayout(req.member.guild.id, req.bot.id);
  const objects = [];
  for (const thread of layout.threads) objects.push(await channelOf({ ...thread, type: 'thread' }));
  const members = layout.threads.filter((t) => t.joined)
    .map((t) => ({ id: String(t.id), user_id: String(req.bot.id), join_timestamp: D.iso(t.created_at), flags: 0 }));
  res.json({ threads: objects, members });
}));

// Bodies too big or not JSON, answered Discord's way.
router.use((err, req, res, next) => {
  if (err.type === 'entity.too.large') return fail(res, 413, 40005, 'Request entity too large');
  if (err.type === 'entity.parse.failed') return fail(res, 400, 50109, 'The request body contains invalid JSON.');
  next(err);
});

// ---- Scheduled events (guildEvents.js) ----

// An event (guildEvents.publicEvent) as Discord's, with its creator.
async function scheduledEventOf(event) {
  return D.scheduledEventObject(event, event.creator_id != null ? await userRow(event.creator_id) : null);
}

// req.event: :eventId, an event of req.member's guild the bot can see.
async function inEvent(req, res, next) {
  const eventId = D.ourId(req.params.eventId);
  const access = eventId != null && await guildEvents.eventAccess(eventId, req.bot.id);
  if (!access || access.event.guild_id !== req.member.guild.id) return fail(res, 404, 10070, 'Unknown Guild Scheduled Event');
  req.event = await guildEvents.loadPublic(eventId);
  next();
}

// Discord's ISO 8601 timestamp as unix s (undefined if not sent, null if null).
function eventTime(value, field) {
  if (value === undefined) return undefined;
  if (value === null) return null;
  const ms = typeof value === 'string' ? Date.parse(value) : NaN;
  if (Number.isNaN(ms)) throw new webhooks.FormError([field], 'Could not interpret "' + String(value) + '" as a timestamp.', 'DATE_TIME_INVALID');
  return Math.floor(ms / 1000);
}

// A create or modify body as guildEvents' fields. Bots' repeating events are on UTC.
async function eventFields(req, body, before = null) {
  const fields = {
    name: body.name,
    description: body.description,
    startTime: eventTime(body.scheduled_start_time, 'scheduled_start_time'),
    endTime: eventTime(body.scheduled_end_time, 'scheduled_end_time'),
  };
  if (body.entity_type !== undefined) {
    if (Number(body.entity_type) === 1) throw new webhooks.FormError(['entity_type'], "Voicaw has no stage channels: use a voice channel (2) or somewhere else (3).", 'BASE_TYPE_CHOICES');
    const type = { 2: 'voice', 3: 'external' }[Number(body.entity_type)];
    if (!type) throw new webhooks.FormError(['entity_type'], 'Value must be one of (1, 2, 3).', 'BASE_TYPE_CHOICES');
    fields.entityType = type;
  }
  if (body.channel_id !== undefined) fields.channelId = body.channel_id == null ? null : D.ourId(body.channel_id);
  if (body.entity_metadata !== undefined) fields.location = body.entity_metadata?.location ?? null;
  // Changing to somewhere else clears the channel, as Discord asks bots to send.
  if (fields.entityType === 'external') fields.channelId = null;
  if (body.recurrence_rule !== undefined) {
    fields.recurrence = body.recurrence_rule;
    fields.timezone = body.recurrence_rule ? (before?.timezone ?? 'UTC') : null;
  }
  if (body.image !== undefined) {
    // Checked first, so a refused request leaves no stored cover behind.
    if (body.image) await guildEvents.checkMayChange(req.member, before, { entity_type: fields.entityType, channel_id: fields.channelId });
    fields.image = body.image ? await guildEvents.storeImageData(body.image, req.bot.id) : null;
  }
  return fields;
}

router.get('/guilds/:guildId/scheduled-events', auth, inGuild, route(async (req, res) => {
  const list = await guildEvents.listEvents(req.member);
  const withCount = ['true', '1'].includes(String(req.query.with_user_count));
  res.json(await Promise.all(list.map(async (event) => {
    const object = await scheduledEventOf(event);
    if (!withCount) delete object.user_count;
    return object;
  })));
}));

router.post('/guilds/:guildId/scheduled-events', auth, limit('event-create', 5, 5000), inGuild, route(async (req, res) => {
  const body = req.body ?? {};
  if (body.entity_type === undefined) throw new webhooks.FormError(['entity_type'], 'This field is required', 'BASE_TYPE_REQUIRED');
  const event = await guildEvents.createEvent(req.member, await eventFields(req, body));
  res.json(await scheduledEventOf(event));
}));

router.get('/guilds/:guildId/scheduled-events/:eventId', auth, inGuild, inEvent, route(async (req, res) => {
  const object = await scheduledEventOf(req.event);
  if (!['true', '1'].includes(String(req.query.with_user_count))) delete object.user_count;
  res.json(object);
}));

// Fields, and `status`: 2 starts it, 3 ends it, 4 cancels it (only before it starts).
router.patch('/guilds/:guildId/scheduled-events/:eventId', auth, limit('event-update', 5, 5000), inGuild, inEvent, route(async (req, res) => {
  const body = req.body ?? {};
  const { status, ...rest } = body;
  let event = req.event;
  const fields = await eventFields(req, rest, event);
  if (Object.values(fields).some((v) => v !== undefined)) event = await guildEvents.updateEvent(req.member, event.id, fields);
  if (status !== undefined && Number(status) !== D.EVENT_STATUS[event.status]) {
    switch (Number(status)) {
      case D.EVENT_STATUS.active:
        event = await guildEvents.startEvent(req.member, event.id);
        break;
      case D.EVENT_STATUS.completed:
        event = await guildEvents.endEvent(req.member, event.id);
        break;
      case D.EVENT_STATUS.canceled:
        if (event.status !== 'scheduled') throw new webhooks.FormError(['status'], 'Only a scheduled event can be cancelled.', 'GUILD_SCHEDULED_EVENT_INVALID_STATUS');
        await guildEvents.cancelEvent(req.member, event.id);
        event = { ...event, status: 'canceled' };
        break;
      default:
        throw new webhooks.FormError(['status'], 'Invalid status change.', 'GUILD_SCHEDULED_EVENT_INVALID_STATUS');
    }
  }
  res.json(await scheduledEventOf(event));
}));

router.delete('/guilds/:guildId/scheduled-events/:eventId', auth, limit('event-delete', 5, 5000), inGuild, inEvent, route(async (req, res) => {
  await guildEvents.cancelEvent(req.member, req.event.id);
  res.status(204).end();
}));

// Who's interested: [{ guild_scheduled_event_id, user, member? }], by user id; `limit` (≤ 100),
// `before` / `after` (user ids), `with_member`.
router.get('/guilds/:guildId/scheduled-events/:eventId/users', auth, inGuild, inEvent, route(async (req, res) => {
  const limitTo = Math.min(Math.max(Number(req.query.limit) || 100, 1), 100);
  const rows = await guildEvents.interestedUsers(req.event.id, {
    limit: limitTo,
    after: req.query.after != null ? D.ourId(req.query.after) ?? 0 : null,
    before: req.query.before != null ? D.ourId(req.query.before) : null,
  });
  const userIds = rows.map((r) => r.user_id);
  const users = new Map((userIds.length ? await db.all(
    `SELECT ${D.USER_COLUMNS} FROM users u WHERE u.id IN (${userIds.map(() => '?').join(',')})`, userIds
  ) : []).map((u) => [u.id, u]));
  const withMember = ['true', '1'].includes(String(req.query.with_member));
  const members = withMember && userIds.length
    ? new Map((await D.guildMembers(req.member.guild.id, { userIds })).map((m) => [Number(m.user.id), m]))
    : new Map();
  res.json(rows.filter((r) => users.has(r.user_id)).map((r) => {
    const member = members.get(r.user_id);
    return {
      guild_scheduled_event_id: String(req.event.id),
      user: D.userObject(users.get(r.user_id)),
      ...(member ? { member: { ...member, user: undefined } } : {}),
    };
  }));
}));

// ---- Levels (Voicaw's own; guildLevels.js) ----
// Settings and changes are snake_case, as the rest of the API: sources by the same names
// (reply_received...). Names left to the app ("" in the settings) read as the English defaults.

const snake = (key) => key.replace(/[A-Z]/g, (c) => `_${c.toLowerCase()}`);
const camel = (key) => key.replace(/_([a-z])/g, (m, c) => c.toUpperCase());

function levelSettingsObject(settings) {
  return {
    enabled: settings.enabled,
    xp_per_level: settings.xpPerLevel,
    xp_name: settings.xpName || 'XP',
    level_name: settings.levelName || 'Level',
    level_short_name: settings.levelShort || 'lvl',
    show_in_member_list: settings.showInMemberList,
    message_cooldown: settings.messageCooldown,
    sources: Object.fromEntries(Object.entries(settings.sources).map(([key, source]) => [snake(key), { enabled: source.enabled, xp: source.xp }])),
  };
}

// The bot API's body as guildLevels.js's patch.
function levelSettingsPatch(body = {}) {
  if (!body || typeof body !== 'object' || Array.isArray(body)) return body;
  const names = { level_short_name: 'levelShort' };
  const patch = {};
  for (const [key, value] of Object.entries(body)) {
    if (key === 'sources' && value && typeof value === 'object' && !Array.isArray(value)) {
      patch.sources = Object.fromEntries(Object.entries(value).map(([source, change]) => [camel(source), change]));
    } else {
      patch[names[key] ?? camel(key)] = value;
    }
  }
  return patch;
}

const memberLevelObject = (guildId, entry, settings) => ({
  guild_id: String(guildId),
  user_id: String(entry.user_id),
  xp: entry.xp,
  level: entry.level,
  rank: entry.rank,
  xp_per_level: settings.xpPerLevel,
});

router.get('/guilds/:guildId/levels', auth, inGuild, route(async (req, res) => {
  res.json(levelSettingsObject(await levels.getSettings(req.member.guild.id)));
}));

// Manage Guild, as in the app.
router.patch('/guilds/:guildId/levels', auth, limit('levels-update', 5, 5000), inGuild, route(async (req, res) => {
  const settings = await levels.updateSettings(req.member, levelSettingsPatch(req.body));
  await announceGuildUpdate(req.member.guild.id);
  res.json(levelSettingsObject(settings));
}));

// The leaderboard, most XP first: `limit` (1–1000, default 100), `offset`.
router.get('/guilds/:guildId/levels/members', auth, inGuild, route(async (req, res) => {
  const guildId = req.member.guild.id;
  const settings = await levels.getSettings(guildId);
  const rows = await levels.leaderboard(guildId, {
    limit: Math.min(Math.max(Number(req.query.limit) || 100, 1), 1000),
    offset: Math.max(Number.parseInt(req.query.offset, 10) || 0, 0),
  });
  res.json(rows.map((row) => memberLevelObject(guildId, row, settings)));
}));

const levelUserId = (req) => (req.params.userId === '@me' ? req.bot.id : D.ourId(req.params.userId));

router.get('/guilds/:guildId/levels/members/:userId', auth, inGuild, route(async (req, res) => {
  const guildId = req.member.guild.id;
  const userId = levelUserId(req);
  await memberOr404(guildId, userId);
  const settings = await levels.getSettings(guildId);
  res.json(memberLevelObject(guildId, await levels.memberLevel(guildId, userId, settings), settings));
}));

// Manage Levels. One of { xp } or { level } (set), { add_xp } or { add_levels } (add; below 0
// takes away).
router.patch('/guilds/:guildId/levels/members/:userId', auth, limit('levels-member', 10, 5000), inGuild, route(async (req, res) => {
  const guildId = req.member.guild.id;
  const body = req.body ?? {};
  const entry = await levels.changeMemberXp(req.member, levelUserId(req), {
    xp: body.xp, level: body.level, addXp: body.add_xp, addLevels: body.add_levels,
  });
  res.json(memberLevelObject(guildId, entry, await levels.getSettings(guildId)));
}));

// ---- List channels' tasks (Voicaw's own) ----
// A list channel (type VOICAW_LIST) holds a tree of tasks with comments (docs/guilds.md, List
// channels). The same actions and rules as the app's (routes/guildTasks.js): View Channel sees
// the board, Edit Tasks changes tasks, Send Messages comments, Manage Messages deletes others'
// comments.

// req.access for :channelId, a list channel the bot can see.
async function inBoard(req, res, next) {
  await inChannel(req, res, () => {
    if (req.access?.channel.type !== 'list') return fail(res, 400, 50024, 'Cannot execute action on this channel type');
    next();
  });
}

// req.task: :taskId on req.access's board.
async function inTask(req, res, next) {
  const task = await getTask(D.ourId(req.params.taskId));
  if (!task || task.channel_id !== req.access.channel.id) return fail(res, 404, 10000, 'Unknown Task');
  req.task = task;
  next();
}

// req.comment: :commentId on req.task.
async function inTaskComment(req, res, next) {
  const comment = await taskActions.getComment(D.ourId(req.params.commentId));
  if (!comment || comment.task_id !== req.task.id) return fail(res, 404, 10000, 'Unknown Comment');
  req.comment = comment;
  next();
}

const taskOf = (req, task) => D.taskObject(task, req.access.channel.guild_id);

async function commentOf(req, comment) {
  return D.taskCommentObject(comment, req.access.channel.guild_id, comment.sender_id != null ? await userRow(comment.sender_id) : null);
}

// A snowflake from a body as our id: undefined and null stay; anything else not an id becomes
// NaN, which the actions refuse.
const bodyId = (value) => (value == null ? value : D.ourId(value) ?? Number.NaN);

// The bot API's task body (snake_case, string ids) as the actions take it.
function taskBody(body) {
  if (!body || typeof body !== 'object' || Array.isArray(body)) return {};
  return {
    title: body.title,
    description: body.description,
    dueDate: body.due_date,
    assigneeIds: Array.isArray(body.assignee_ids) ? body.assignee_ids.map(bodyId) : body.assignee_ids,
    labelIds: Array.isArray(body.label_ids) ? body.label_ids.map(bodyId) : body.label_ids,
    completed: body.completed,
    parentId: bodyId(body.parent_id),
  };
}

// Every task on the board, siblings in order (parent_id and position make the tree).
router.get('/channels/:channelId/tasks', auth, inBoard, route(async (req, res) => {
  res.json((await boardTasks(req.access.channel.id)).map((task) => taskOf(req, task)));
}));

router.get('/channels/:channelId/tasks/:taskId', auth, inBoard, inTask, route(async (req, res) => {
  res.json(taskOf(req, req.task));
}));

// { title, description?, due_date?, assignee_ids?, label_ids?, parent_id? }: last among its
// parent's subtasks.
router.post('/channels/:channelId/tasks', auth, limit('task-create', 5, 5000), inBoard, route(async (req, res) => {
  const body = taskBody(req.body);
  delete body.completed;
  res.status(201).json(taskOf(req, await taskActions.createTask(req.access, req.bot.id, body)));
}));

// Any of { title, description, due_date, assignee_ids, label_ids, completed }.
router.patch('/channels/:channelId/tasks/:taskId', auth, limit('task-update', 10, 5000), inBoard, inTask, route(async (req, res) => {
  const body = taskBody(req.body);
  delete body.parentId; // moved with /position
  res.json(taskOf(req, await taskActions.updateTask(req.access, req.task, req.bot.id, body)));
}));

// { parent_id, before_id }: under `parent_id` (null: the top level), just before its subtask
// `before_id` (null: last). Answers the siblings' new { id, parent_id, position }.
router.put('/channels/:channelId/tasks/:taskId/position', auth, limit('task-move', 10, 5000), inBoard, inTask, route(async (req, res) => {
  const placed = await taskActions.moveTask(req.access, req.task, {
    parentId: bodyId(req.body?.parent_id), beforeId: bodyId(req.body?.before_id),
  });
  res.json(placed.map(D.taskPositionObject));
}));

// With its subtasks and their comments.
router.delete('/channels/:channelId/tasks/:taskId', auth, limit('task-delete', 5, 5000), inBoard, inTask, route(async (req, res) => {
  await taskActions.deleteTask(req.access, req.task);
  res.status(204).end();
}));

// The board's labels, by name.
router.get('/channels/:channelId/task-labels', auth, inBoard, route(async (req, res) => {
  res.json((await boardLabels(req.access.channel.id)).map((label) => D.taskLabelObject(label, req.access.channel.guild_id)));
}));

// { name, color? } (an RGB integer; left out, a colour the board doesn't use yet).
router.post('/channels/:channelId/task-labels', auth, limit('task-label', 5, 5000), inBoard, route(async (req, res) => {
  const label = await taskActions.createLabel(req.access, req.bot.id, { name: req.body?.name, color: req.body?.color });
  res.status(201).json(D.taskLabelObject(label, req.access.channel.guild_id));
}));

// req.label: :labelId on req.access's board.
async function inTaskLabel(req, res, next) {
  const label = await getLabel(D.ourId(req.params.labelId));
  if (!label || label.channel_id !== req.access.channel.id) return fail(res, 404, 10000, 'Unknown Label');
  req.label = label;
  next();
}

// Any of { name, color }.
router.patch('/channels/:channelId/task-labels/:labelId', auth, limit('task-label', 5, 5000), inBoard, inTaskLabel, route(async (req, res) => {
  const label = await taskActions.updateLabel(req.access, req.label, { name: req.body?.name, color: req.body?.color });
  res.json(D.taskLabelObject(label, req.access.channel.guild_id));
}));

// Takes it off every task too.
router.delete('/channels/:channelId/task-labels/:labelId', auth, limit('task-label', 5, 5000), inBoard, inTaskLabel, route(async (req, res) => {
  await taskActions.deleteLabel(req.access, req.label);
  res.status(204).end();
}));

// Oldest first.
router.get('/channels/:channelId/tasks/:taskId/comments', auth, inBoard, inTask, route(async (req, res) => {
  const rows = await taskActions.taskComments(req.task.id);
  const objects = [];
  for (const row of rows) objects.push(await commentOf(req, row));
  res.json(objects);
}));

router.post('/channels/:channelId/tasks/:taskId/comments', auth, limit('task-comment', 5, 5000), inBoard, inTask, route(async (req, res) => {
  const comment = await taskActions.addComment(req.access, req.task, req.bot.id, req.body?.content);
  res.status(201).json(await commentOf(req, comment));
}));

// Its own only.
router.patch('/channels/:channelId/tasks/:taskId/comments/:commentId', auth, limit('task-comment', 5, 5000), inBoard, inTask, inTaskComment, route(async (req, res) => {
  const comment = await taskActions.editComment(req.access, req.comment, req.bot.id, req.body?.content);
  res.json(await commentOf(req, comment));
}));

// Its own, or anyone's with Manage Messages.
router.delete('/channels/:channelId/tasks/:taskId/comments/:commentId', auth, limit('task-comment', 5, 5000), inBoard, inTask, inTaskComment, route(async (req, res) => {
  await taskActions.deleteComment(req.access, req.comment, req.bot.id);
  res.status(204).end();
}));

// ---- Document channels' documents (Voicaw's own) ----
// A document channel (type VOICAW_DOCUMENTS) holds markdown documents, each with reactions and
// replies (docs/guilds.md, Document channels). The same actions and rules as the app's
// (routes/guildDocuments.js): View Channel sees them, Create Documents writes new ones and edits
// its own (and others' opened to editing), Manage Messages edits and deletes anyone's, Add
// Reactions reacts. Replies are messages with `document_id`, through the message routes above.

// req.access for :channelId, a document channel the bot can see.
async function inDocChannel(req, res, next) {
  await inChannel(req, res, () => {
    if (req.access?.channel.type !== 'doc') return fail(res, 400, 50024, 'Cannot execute action on this channel type');
    next();
  });
}

// req.document: :documentId in req.access's channel, content and all.
async function inDocument(req, res, next) {
  const document = await getDocument(D.ourId(req.params.documentId));
  if (!document || document.channel_id !== req.access.channel.id) return fail(res, 404, 10000, 'Unknown Document');
  req.document = document;
  next();
}

const documentOf = (req, document) => D.documentObject(document, req.access.channel.guild_id, req.bot.id);

// The bot API's document body as the actions take it (they check each field).
function documentBody(body) {
  if (!body || typeof body !== 'object' || Array.isArray(body)) return {};
  const { title, content, cover, open_editing: openEditing, version } = body;
  return { title, content, cover, open_editing: openEditing, version };
}

// Images for documents: up to 10 files, sent as messages' attachments are (multipart, `files[n]`,
// optional `payload_json` with `attachments: [{ id, filename, description }]`), stored on Voicaw
// as a message's files are. Answers their attachment objects; a `url` goes in a document's
// content (`![alt](url)`) or `cover`. A document showing one keeps it (uploads.js links it when
// the document is saved); one no document uses within a day is deleted (UNSENT_SECONDS).
// Only PNG, JPEG, GIF, WebP and AVIF, by what the file holds: its type is set from that, so it's
// always served as the image it is.
const DOCUMENT_IMAGE_TYPES = { png: 'image/png', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp' };

async function documentImage({ field, file }, index) {
  const data = Buffer.from(await file.arrayBuffer());
  let type = null;
  try {
    const meta = await sharp(data, { limitInputPixels: 100_000_000 }).metadata();
    type = meta.format === 'heif' ? (meta.compression === 'av1' ? 'image/avif' : null) : DOCUMENT_IMAGE_TYPES[meta.format];
  } catch {
    // Not an image sharp can read.
  }
  if (!type) throw new webhooks.FormError(['files', index], 'Must be a PNG, JPEG, GIF, WebP or AVIF image.', 'FILE_TYPE_INVALID');
  return { field, file: new File([data], file.name, { type }) };
}

router.post('/channels/:channelId/documents/attachments', auth, limit('document-upload', 5, 10000), webhooks.parseBody, inDocChannel, route(async (req, res) => {
  requirePermission(req.access.permissions, PERMISSIONS.CREATE_DOCUMENTS);
  const { body, files } = await webhooks.readBody(req);
  if (!files.length) throw new webhooks.FormError(['files'], 'At least one file is required.', 'BASE_TYPE_REQUIRED');
  const images = [];
  for (const [index, file] of files.entries()) images.push(await documentImage(file, index));
  res.status(201).json(await webhooks.storeFiles(images, body.attachments));
}));

// Every document, newest first, each without its content (`content_start`: its first 1000
// characters).
router.get('/channels/:channelId/documents', auth, inDocChannel, route(async (req, res) => {
  res.json((await channelDocuments(req.access.channel.id)).map((document) => documentOf(req, document)));
}));

router.get('/channels/:channelId/documents/:documentId', auth, inDocChannel, inDocument, route(async (req, res) => {
  res.json(documentOf(req, req.document));
}));

// { title, content?, cover?, open_editing? }
router.post('/channels/:channelId/documents', auth, limit('document-create', 5, 10000), inDocChannel, route(async (req, res) => {
  const body = documentBody(req.body);
  delete body.version;
  res.status(201).json(documentOf(req, await documentActions.createDocument(req.access, req.bot.id, body)));
}));

// Any of { title, content, cover, open_editing }, and `version` (the one the bot read): given,
// a document saved since is 409 with the newer `document`; left out, the edit replaces whatever
// is saved. Either way, people editing it live save first and then load the bot's version.
router.patch('/channels/:channelId/documents/:documentId', auth, limit('document-update', 5, 5000), inDocChannel, inDocument, route(async (req, res) => {
  try {
    const document = await documentActions.updateDocument(req.access, req.document, req.bot.id, documentBody(req.body), { versionOptional: true });
    res.json(documentOf(req, document));
  } catch (err) {
    if (!(err instanceof ActionError && err.status === 409 && err.extra?.document)) throw err;
    res.status(409).json({ message: err.message, code: 0, error: err.message, document: documentOf(req, err.extra.document) });
  }
}));

// With its replies and reactions.
router.delete('/channels/:channelId/documents/:documentId', auth, limit('document-delete', 5, 5000), inDocChannel, inDocument, route(async (req, res) => {
  await documentActions.deleteDocument(req.access, req.document, req.bot.id);
  res.status(204).end();
}));

router.put('/channels/:channelId/documents/:documentId/reactions/:emoji/@me', auth, limit('reaction', 4, 1000), inDocChannel, inDocument, route(async (req, res) => {
  const emoji = await emojiFromUrl(req, { adding: true });
  try {
    await documentActions.addDocumentReaction(req.access, req.document, req.bot.id, emoji);
  } catch (err) {
    if (!(err instanceof ActionError && err.status === 409)) throw err; // already there: fine, as in Discord
  }
  res.status(204).end();
}));

router.delete('/channels/:channelId/documents/:documentId/reactions/:emoji/@me', auth, limit('reaction', 4, 1000), inDocChannel, inDocument, route(async (req, res) => {
  const emoji = await emojiFromUrl(req);
  const reaction = await db.get(
    'SELECT id, document_id, user_id, emoji FROM guild_document_reactions WHERE document_id = ? AND user_id = ? AND emoji = ?',
    [req.document.id, req.bot.id, emoji]
  );
  if (reaction) await documentActions.removeDocumentReaction(req.access, reaction, req.bot.id);
  res.status(204).end();
}));

// Who reacted with `emoji`: `limit` (1–100, default 25) users `after` a user id.
router.get('/channels/:channelId/documents/:documentId/reactions/:emoji', auth, inDocChannel, inDocument, route(async (req, res) => {
  const emoji = await emojiFromUrl(req);
  const max = Math.min(Math.max(Number(req.query.limit) || 25, 1), 100);
  const rows = await db.all(
    `SELECT ${D.USER_COLUMNS} FROM guild_document_reactions r JOIN users u ON u.id = r.user_id
     WHERE r.document_id = ? AND r.emoji = ? AND r.user_id > ? ORDER BY r.user_id LIMIT ?`,
    [req.document.id, emoji, D.ourId(req.query.after) ?? 0, max]
  );
  res.json(rows.map(D.userObject));
}));

// ---- Discord's CDN ----

// Libraries build picture links from Discord's CDN; pointing their CDN address at
// https://<api>/api/cdn makes those links work (redirects to our pictures).
const cdn = express.Router();
cdn.get('/avatars/:userId/:file', async (req, res) => {
  const user = await db.get('SELECT id, avatar FROM users WHERE id = ?', [D.ourId(req.params.userId)]);
  if (!user?.avatar) return res.status(404).end();
  res.redirect(302, `${config.s3Endpoint}/profile-pics/${user.id}/${user.avatar}.webp`);
});
cdn.get('/icons/:guildId/:file', async (req, res) => {
  const guild = await db.get('SELECT id, icon_version FROM guilds WHERE id = ?', [D.ourId(req.params.guildId)]);
  if (!guild?.icon_version) return res.status(404).end();
  res.redirect(302, `${config.s3Endpoint}/guild-icons/${guild.id}?v=${guild.icon_version}`);
});
cdn.get('/guild-events/:eventId/:file', async (req, res) => {
  // Only with the cover's hash, which a bot learns from an event it can see: ids alone count up.
  const event = await guildEvents.getEvent(D.ourId(req.params.eventId));
  const hash = event && D.eventImageHash(event);
  if (!hash || req.params.file.replace(/\.[a-z]+$/i, '') !== hash) return res.status(404).end();
  res.redirect(302, event.image);
});
cdn.get('/soundboard-sounds/:soundId', (req, res) => {
  const id = D.ourId(req.params.soundId);
  if (id == null) return res.status(404).end();
  res.redirect(302, soundboard.soundUrl(id));
});
cdn.get('/emojis/:file', (req, res) => {
  const id = D.ourId(String(req.params.file).split('.')[0]);
  if (id == null) return res.status(404).end();
  res.redirect(302, `${config.s3Endpoint}/emojis/${id}`);
});

// Any other path under the bot API: Discord's 404.
const notFound = (req, res) => fail(res, 404, 0, '404: Not Found');

module.exports = router;
module.exports.cdn = cdn;
module.exports.notFound = notFound;
module.exports.API_VERSION = API_VERSION;
module.exports.guildChannels = guildChannels;
module.exports.guildObject = guildObject;
module.exports.channelOf = channelOf;
module.exports.scheduledEventOf = scheduledEventOf;
module.exports.now = now;
