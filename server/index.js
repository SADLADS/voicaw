const config = require('./config'); // first: loads .env and checks it
const express = require('express');
const cors = require('cors');
const { clients, attachWebSocketServer } = require('./sockets');
const { getSetting, uploadLimitBytes } = require('./appSettings');
const { RENEWED_TOKEN_HEADER } = require('./auth');

// The HTTP API (all under /api). Required by tests as-is; the port and the websocket server
// only exist when this file is run as the server (`node index.js`).
const app = express();
// nginx (on this machine) proxies every request, so the client's address is the last one it
// adds to X-Forwarded-For; req.ip then is the visitor, not 127.0.0.1 (rate limits use it).
app.set('trust proxy', 'loopback');
// Before the bodies are read, so that a page can read the answer when one is refused.
app.use(cors({
  origin(origin, callback) {
    if (!origin || config.allowedOrigins.includes(origin)) callback(null, true);
    else callback(Object.assign(new Error(`Origin ${origin} Not allowed by CORS`), { type: 'origin.refused', status: 403 }));
  },
  credentials: true,
  // A renewed login token (auth.js), which the page must be able to read.
  exposedHeaders: [RENEWED_TOKEN_HEADER],
}));

// Webhook routes and the bot API (/api/v<n>/) parse their own bodies (bigger JSON for pictures,
// forms, files; Discord's errors); see routes/webhooks.js and routes/botApi.js. Saving a
// document (routes/guildDocuments.js, up to 100,000 characters) takes more than express's
// default 100 kB (nginx takes 1 MB), as do a bot's picture (routes/applications.js), a
// group DM's (routes/groupDms.js) and a history import's batches and lists (routes/guildImports.js).
const json = express.json();
const documentJson = express.json({ limit: '1mb' });
const DOCUMENT_PATH = /^\/api\/(guilds\/\d+\/imports(\/\d+\/(messages|mapping|known))?|channels\/\d+\/documents|documents\/\d+(\/collab(\/\w+)?)?|applications\/\d+|group-dms\/[0-9a-f-]{36})$/;
app.use((req, res, next) => {
  if (/\/webhooks(\/|$)/.test(req.path) || /^\/api\/v\d+\//.test(req.path)) return next();
  return (DOCUMENT_PATH.test(req.path) ? documentJson : json)(req, res, next);
});
// A request without a JSON body has an empty one, so routes can read its fields (and refuse
// what's missing) instead of failing on `undefined`.
app.use((req, res, next) => {
  req.body ??= {};
  next();
});

app.get('/api/config', async (req, res) => {
  res.json({
    s3Endpoint: config.s3Endpoint,
    maxPlaintextLength: config.maxPlaintextLength,
    vapidPublicKey: config.vapid.publicKey,
    voiceEnabled: require('./voiceRegions').available(),
    // The emoji picker's GIFs tab (a Klipy key, from .env or Settings → Admin).
    gifsEnabled: Boolean(await getSetting('klipyApiKey')),
    // Who can sign up (signups.js): 'open', 'invite' or 'request'. The sign-up form follows it,
    // asking why they want to join while it's 'request' ('optional' or 'required').
    signupMode: await getSetting('signupMode'),
    signupReason: await getSetting('signupReason'),
    // The biggest attachment anyone may send (Settings → Admin's File size limit).
    maxUploadBytes: await uploadLimitBytes(),
    // The terms of use registering accepts (terms.js).
    termsVersion: require('./terms').TERMS_VERSION,
    // Whether guilds' administrators may import history (Settings → Admin, guildImports.js).
    historyImports: (await getSetting('historyImports')) !== 'off',
    // For apps that chose this server on the login screen (config.js).
    ...(config.publicWebsocketUrl && { websocketUrl: config.publicWebsocketUrl }),
    termsUrl: config.termsUrl,
    privacyUrl: config.privacyUrl,
  });
});

app.use('/api', require('./routes/auth'));
app.use('/api', require('./routes/sessions'));
app.use('/api', require('./routes/dms'));
app.use('/api', require('./routes/reactions'));
app.use('/api', require('./routes/guilds'));
app.use('/api', require('./routes/guildMessages'));
app.use('/api', require('./routes/threads'));
app.use('/api', require('./routes/guildSearch'));
app.use('/api', require('./routes/guildImports'));
app.use('/api', require('./routes/guildRoles'));
app.use('/api', require('./routes/guildEmojis'));
app.use('/api', require('./routes/soundboard'));
app.use('/api', require('./routes/guildTasks'));
app.use('/api', require('./routes/guildDocuments'));
app.use('/api', require('./routes/guildEvents'));
app.use('/api', require('./routes/guildLevels'));
app.use('/api', require('./routes/auditLog'));
app.use('/api', require('./routes/voice'));
app.use('/api', require('./routes/watchParty'));
app.use('/api', require('./routes/mediaServers'));
app.use('/api', require('./routes/calls'));
app.use('/api', require('./routes/groupDms'));
app.use('/api', require('./routes/conversationSettings'));
app.use('/api', require('./routes/preferences'));
app.use('/api', require('./routes/dictionary'));
app.use('/api', require('./routes/emojiUsage'));
app.use('/api', require('./routes/typing'));
app.use('/api', require('./routes/polls'));
app.use('/api', require('./routes/push'));
app.use('/api', require('./routes/uploads'));
app.use('/api', require('./routes/avatars'));
app.use('/api', require('./routes/activities'));
app.use('/api', require('./routes/gifs'));
app.use('/api', require('./routes/admin'));
app.use('/api', require('./routes/blocks'));
app.use('/api', require('./routes/friends'));
app.use('/api', require('./routes/userProfiles'));
app.use('/api', require('./routes/reports'));
app.use('/api', require('./routes/testerRequests'));
app.use('/api', require('./routes/applications'));
app.use('/api', require('./routes/interactions'));
app.use('/api', require('./routes/botDms'));
app.use('/api', require('./routes/inbox'));
app.use('/api', require('./routes/recentChats'));
app.use('/api', require('./routes/linkRules'));
// Bots: Discord's API for bots (docs/bots.md), at Discord's versioned paths, and links to
// pictures in Discord's CDN's shape.
const botApi = require('./routes/botApi');
app.use(['/api/v10', '/api/v9'], botApi);
app.use('/api/cdn', botApi.cdn);
// Discord's API also has versioned paths (/api/v10/webhooks/...); webhook clients use them.
// (Longest first: Express hands a request to the first path that matches.)
app.use(['/api/v10', '/api/v9', '/api/v8', '/api/v7', '/api/v6', '/api'], require('./routes/webhooks'));
app.use(['/api/v10', '/api/v9'], botApi.notFound);

// Must be registered after all routes: Express only routes errors to error-handling
// middleware added later in the stack. (Express 5 also sends rejected async handlers here.)
app.use((err, req, res, next) => {
  // A body express couldn't take (body-parser's errors, which carry a `type`), or a site that
  // isn't allowed (cors, above): the request's fault, not ours, so it isn't logged as an error.
  if (err.type && err.status >= 400 && err.status < 500 && !res.headersSent) {
    const reasons = { 403: 'This site may not use the API', 413: 'That request is too big' };
    return res.status(err.status).json({ error: reasons[err.status] ?? 'Invalid request body' });
  }
  console.error('--- Unhandled Error ---');
  console.error(`Route: ${req.method} ${req.originalUrl}`);
  console.error(err.stack);
  if (res.headersSent) return next(err);
  res.status(500).json({ error: 'An internal server error occurred.' });
});

// Exposed so tests can simulate connected sockets.
app.locals.clients = clients;

module.exports = app;

if (require.main === module) {
  const server = app.listen(config.port, config.host, (err) => {
    if (err) {
      console.error('Failed to start server:', err);
      process.exit(1);
    }
    console.log(`Server running on ${config.host}:${config.port} (max message length ${config.maxPlaintextLength})`);
  });
  attachWebSocketServer(server);
  // A promise nobody awaited failing is logged, not fatal: Node's default (exiting) would let
  // one bad request or message restart the API for everyone. Uncaught synchronous exceptions
  // still exit, as before.
  process.on('unhandledRejection', (err) => console.error('Unhandled rejection', err));
  // Who's in voice right now, in case the API restarted while people were talking.
  require('./voice').restoreFromLiveKit();
  // Profile pictures from before they were processed (a one-off; nothing to do afterwards).
  require('./avatars').migrateLegacyAvatars();
  // Posts "poll ended" rows as polls close.
  require('./pollTimers').startPollTimers();
  // Starts, ends and cancels scheduled events on time (guildEvents.js).
  require('./guildEvents').startEventTimers();
  // XP for time in voice, and forgetting old once-only awards (guildLevels.js).
  require('./guildLevels').startLevelTimers();
  // Deletes files nothing uses any more (uploads.js).
  require('./uploads').startUploadCleanup();
  // Forgets sessions unused for 30 days (auth.js).
  require('./auth').startSessionCleanup();
  // Moves open game sessions' ends on, and forgets those over 30 days old (activityHistory.js).
  require('./activityHistory').startActivityHistory();
  // Forgets sign-up and Android tester requests decided over a year ago (signups.js,
  // routes/testerRequests.js).
  require('./signups').startHistoryPrune();
  require('./routes/testerRequests').startHistoryPrune();
  // The tracking parameter list for cleaning pasted links, downloaded daily (linkRules.js).
  require('./linkRules').startLinkRules();
  // Documents being edited live are saved a moment after each change (documentCollab.js);
  // stopping (pm2 sends SIGINT, then kills after 1.6 s) saves what's left first.
  for (const signal of ['SIGINT', 'SIGTERM']) {
    process.once(signal, () => {
      const timeout = new Promise((resolve) => setTimeout(resolve, 1000));
      Promise.race([require('./documentCollab').saveAll(), timeout])
        .catch((err) => console.error('Failed to save live documents', err))
        .finally(() => process.exit(0));
    });
  }
}
