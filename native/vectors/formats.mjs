// Today's app opening every encrypted format: `openers[name](input)` gives what the app gets (JSON;
// bytes as base64), or throws when it refuses. crypto.mjs records what they say for the Rust
// tests, and read.mjs runs them on what Rust made, so both directions are held to the same.
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import * as opaque from '@serenity-kit/opaque';
import { createServer } from 'vite';

const client = fileURLToPath(new URL('../../client/', import.meta.url));
const FILES = [
  'encryptionService', 'groupCrypto', 'attachmentCrypto', 'chunkedAttachment', 'linkPreviewCrypto',
  'postQuantum', 'safetyNumber',
];

const vite = await createServer({
  root: client, configFile: false, appType: 'custom', logLevel: 'error', optimizeDeps: { noDiscovery: true },
  server: { middlewareMode: true, hmr: false, ws: false, watch: null },
});
const load = (name) => vite.ssrLoadModule(`/src/services/${name}.js`);
export const app = Object.assign({}, ...await Promise.all(FILES.map(load)));
await vite.close();
await opaque.ready;
export { opaque };

/** Changes when the code the vectors come from does. */
export function sourcesHash(...more) {
  const hash = createHash('sha256');
  for (const name of FILES) hash.update(readFileSync(`${client}src/services/${name}.js`));
  for (const name of ['formats.mjs', 'crypto.mjs']) hash.update(readFileSync(new URL(name, import.meta.url)));
  for (const value of more) hash.update(value);
  return hash.digest('hex');
}

export const b64 = (bytes) => Buffer.from(bytes).toString('base64');
export const bytes = (text) => new Uint8Array(Buffer.from(text, 'base64'));
export const sha256 = (data) => createHash('sha256').update(data).digest('base64');

// `input.keys`: { mine: private key (PKCS#8), theirs: public key }; the purpose says which key they make.
const DERIVE = {
  dm: app.deriveConversationKey, notes: app.deriveNotesKey, dictionary: app.deriveDictionaryKey, emojiUsage: app.deriveEmojiUsageKey,
};
export const pairKey = async (purpose, { mine, theirs }) => DERIVE[purpose](await app.importEncryptionPrivateKey(mine), theirs);
export const groupKey = (key) => app.importGroupKey(bytes(key));
const plainRecord = ({ signed: _, ...name }) => name;

export const openers = {
  // ---- keys and backups
  'encryptionKey.verify': (keys) => app.verifyEncryptionKey(keys),
  'keyBackup.open': ({ exportKey, backup }) => app.unwrapKeyBackup(exportKey, backup),
  'recoveryBackup.open': ({ code, backup }) => app.unwrapRecoveryBackup(code, backup),
  'recoveryCode.normalize': ({ text }) => app.normalizeRecoveryCode(text),
  'recoveryCode.auth': async ({ code }) => {
    const auth = await app.recoveryAuth(code);
    return { auth, verifier: await app.recoveryVerifier(auth) };
  },
  'safetyNumber': ({ a, b }) => app.computeSafetyNumber(a, b),
  // Logs in with the password against the record, as the server would: the client's exportKey.
  'opaque.login': ({ serverSetup, registrationRecord, userIdentifier, password }) => {
    const { clientLoginState, startLoginRequest } = opaque.client.startLogin({ password });
    const { serverLoginState, loginResponse } = opaque.server.startLogin({ serverSetup, userIdentifier, registrationRecord, startLoginRequest });
    const done = opaque.client.finishLogin({ clientLoginState, loginResponse, password });
    if (!done) throw new Error('Wrong password');
    const { sessionKey } = opaque.server.finishLogin({ finishLoginRequest: done.finishLoginRequest, serverLoginState });
    if (sessionKey !== done.sessionKey) throw new Error('Different session keys');
    return { exportKey: done.exportKey };
  },

  // ---- DMs, notes and what only you read
  'dm.open': async ({ purpose = 'dm', keys, senderId, recipientId, envelope }) =>
    app.openDmMessage(envelope, await pairKey(purpose, keys), app.dmContext(senderId, recipientId)),
  'message.misplaced': ({ sent, row, now }) => app.messageMisplaced(sent, row, { now }),
  'message.repeated': ({ rows }) => app.markRepeatedMessages(rows),
  'reaction.open': async ({ keys, messageId, reactorId, senderId, recipientId, envelope }) =>
    app.decryptReaction(envelope, await pairKey('dm', keys), app.reactionContext(messageId, reactorId, senderId, recipientId)),
  'callKey.open': async ({ keys, callId, callerId, calleeId, envelope }) =>
    b64(await app.decryptCallKey(envelope, await pairKey('dm', keys), app.callKeyContext(callId, callerId, calleeId))),
  'dictionary.open': async ({ keys, userId, envelope }) => app.decryptDictionary(envelope, await pairKey('dictionary', keys), userId),
  'emojiUsage.open': async ({ keys, userId, envelope }) => {
    const { tone = null, ...usage } = await app.decryptEmojiUsage(envelope, await pairKey('emojiUsage', keys), userId);
    return { ...usage, tone };
  },

  // ---- group DMs
  'groupLog.verify': async ({ groupId, entries }) => {
    const log = await app.verifyGroupLog(groupId, entries);
    return {
      members: [...log.members], identityKeys: [...log.identityKeys], ownerId: log.ownerId,
      membersAt: log.membersAt.map((ids) => [...ids]), nextSeq: log.nextSeq, prevHash: log.prevHash, hashes: log.hashes,
    };
  },
  // The app never gives the key itself out, so `probe` is a text encrypted with it.
  'groupKey.unwrap': async ({ keys, groupId, epoch, logSeq, creatorId, memberId, envelope, probe }) => {
    const mine = await app.importEncryptionPrivateKey(keys.mine);
    const key = await app.unwrapGroupKey(envelope, mine, keys.theirs, app.groupKeyContext(groupId, epoch, logSeq, creatorId, memberId));
    return app.decryptMessage(probe, key, 'probe');
  },
  'groupMessage.open': async ({ key, groupId, epoch, senderId, replyTo, editOf, identityKey, envelope }) => app.decryptGroupMessage(
    envelope, await groupKey(key), app.groupMessageContext(groupId, epoch, senderId), identityKey,
    app.messageSignatureContext({ groupId, epoch, senderId, replyTo, editOf }),
  ),
  'groupReaction.open': async ({ key, groupId, epoch, messageId, reactorId, identityKey, envelope }) => app.decryptGroupReaction(
    envelope, await groupKey(key), app.groupReactionContext(groupId, messageId, reactorId), identityKey,
    app.reactionSignatureContext({ groupId, epoch, messageId, reactorId }),
  ),
  'groupCallKey.open': async ({ key, callId, groupId, epoch, callerId, identityKey, envelope }) => b64(await app.decryptGroupCallKey(
    envelope, await groupKey(key), app.groupCallKeyContext(callId, groupId, epoch, callerId), identityKey,
    app.callKeySignatureContext({ callId, groupId, epoch, callerId }),
  )),
  'groupName.open': async ({ key, groupId, epoch, identityKeys, envelope }) =>
    plainRecord(await app.openGroupName(envelope, await groupKey(key), groupId, epoch, (id) => identityKeys[id])),
  'groupName.clean': ({ name }) => app.cleanGroupName(name),
  'groupPicture.open': async ({ groupId, picture, data }) => b64(await app.decryptGroupPicture(data, picture, groupId)),

  // ---- link previews in both
  'dmPreviews.open': async ({ keys, messageId, senderId, recipientId, content, text, envelope }) =>
    app.openDmPreviews(envelope, content, text, await pairKey('dm', keys), app.dmPreviewsContext(messageId, senderId, recipientId)),
  'groupPreviews.open': async ({ key, groupId, epoch, messageId, senderId, identityKey, content, text, envelope }) => app.openGroupPreviews(
    envelope, content, text, await groupKey(key), app.groupPreviewsContext(groupId, epoch, messageId, senderId), identityKey,
    app.groupPreviewsSignatureContext(groupId, epoch, messageId, senderId),
  ),

  // ---- attachments
  'attachment.parseUrl': ({ url }) => {
    const found = app.parseAttachmentUrl(url);
    return found && { ...found, ...(found.waveform && { waveform: b64(found.waveform) }) };
  },
  'attachment.openV1': async ({ key, data }) => b64(await app.decryptAttachment(bytes(data), key)),
  'attachment.openThumbnail': async ({ key, data }) => b64(await app.decryptThumbnail(bytes(data), key)),
  'attachment.openPoster': async ({ key, data }) => b64(await app.decryptPoster(bytes(data), key)),
  // `file`: in data/, for one too big for JSON. The answer is the plaintext's SHA-256.
  'attachment.open': async ({ key, nonce, size, data, file }) => {
    const stored = file ? new Uint8Array(readFileSync(new URL(`data/${file}`, import.meta.url))) : bytes(data);
    return sha256(await app.decryptChunkedAttachment(stored, key, nonce, size));
  },
  'attachment.openRange': async ({ key, nonce, size, file, start, end }) => {
    const range = app.encryptedRange(start, end, size);
    const stored = new Uint8Array(readFileSync(new URL(`data/${file}`, import.meta.url)));
    const plain = await app.decryptChunks(await app.importChunkKey(key), nonce, size, range.first, stored.subarray(range.from, range.to + 1));
    return { range, sha256: sha256(plain) };
  },

  // ---- post-quantum
  'pqKeys.public': ({ secrets }) => app.pqPublicKeys(secrets),
  'pqKeys.verify': (keys) => app.verifyPqKeys(keys),
  'pqKeys.in': ({ userKeys }) => app.pqSecretsIn(userKeys),
  'kemKey.hash': ({ kemKey }) => app.kemKeyHash(kemKey),
  'selfKey.open': async ({ selfSecret, purpose, envelope }) => app.decryptMessage(envelope, await app.deriveSelfKey(selfSecret, purpose), 'probe'),
  'hybridKey.unwrap': async ({ keys, myEncryptionKey, kemSeed, userA, userB, epoch, creatorId, memberId, envelope }) => b64(await app.unwrapKeyHybrid(envelope, {
    myEncryptionPrivateKey: await app.importEncryptionPrivateKey(keys.mine), myEncryptionKey, kemSeed, creatorEncryptionKey: keys.theirs,
    context: app.dmEpochKeyContext(userA, userB, epoch, creatorId, memberId),
  })),
};

/** What the app answers to a case: { result }, or { refused: true }. */
export async function answer({ open, input }) {
  if (!openers[open]) throw new Error(`Nothing opens ${open}`);
  try {
    // Through JSON, as Rust reads it.
    return JSON.parse(JSON.stringify({ result: await openers[open](input) ?? null }));
  } catch {
    return { refused: true };
  }
}
