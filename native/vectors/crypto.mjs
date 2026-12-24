// Every encrypted format as today's app makes it, with damaged and wrong-key ones it refuses, for the
// Rust tests: node native/vectors/crypto.mjs [--new]
//
// Keys, nonces and signatures are random, so data/crypto.json is only made again when the code it
// comes from changes (or with --new). read.mjs checks the app still answers the same. The keys
// in it were made for this and protect nothing.
import { isDeepStrictEqual } from 'node:util';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { answer, app, b64, bytes, groupKey, opaque, pairKey, sha256, sourcesHash } from './formats.mjs';

const OUT = new URL('data/crypto.json', import.meta.url);
const FILE = 'attachment.bin';

if (existsSync(OUT) && !process.argv.includes('--new')) {
  const saved = JSON.parse(readFileSync(OUT, 'utf8'));
  if (saved.sources === sourcesHash()) process.exit();
}

const cases = [];
async function add(name, open, input, wanted) {
  if (cases.some((c) => c.name === name)) throw new Error(`Two cases called ${name}`);
  // As it's read back.
  const plain = JSON.parse(JSON.stringify(input));
  const got = await answer({ open, input: plain });
  if (!wanted(got)) throw new Error(`${name} (${open}): unexpected ${JSON.stringify(got).slice(0, 300)}`);
  cases.push({ name, open, input: plain, ...got });
}
const same = (result) => (got) => isDeepStrictEqual(got, { result: JSON.parse(JSON.stringify(result)) });
/** A case that opens, to `result` (`has`: at least these fields). */
const opens = (name, open, input, result) => add(name, open, input, same(result));
const has = (name, open, input, fields) => add(name, open, input, ({ result }) => Boolean(result)
  && Object.entries(fields).every(([key, value]) => isDeepStrictEqual(result[key], value)));
const refuses = (name, open, input) => add(name, open, input, (got) => got.refused === true);

const te = new TextEncoder();
/** An envelope ("v2.<base64>", or plain base64) with one bit changed, `at` bytes in (from the end if negative). */
function damaged(envelope, at = -1) {
  const [, prefix, body] = /^(v\d\.)?(.*)$/s.exec(envelope);
  const data = bytes(body);
  data[at < 0 ? data.length + at : at] ^= 1;
  return (prefix ?? '') + b64(data);
}
/** The refusals every envelope has: each part of it damaged, cut short, or of an unknown version. */
async function refusesDamage(name, open, input, field = 'envelope') {
  const good = input[field];
  await refuses(`${name}, its nonce damaged`, open, { ...input, [field]: damaged(good, 0) });
  await refuses(`${name}, its text damaged`, open, { ...input, [field]: damaged(good, 14) });
  await refuses(`${name}, its tag damaged`, open, { ...input, [field]: damaged(good) });
  await refuses(`${name}, cut short`, open, { ...input, [field]: good.slice(0, 23) });
  await refuses(`${name}, no envelope at all`, open, { ...input, [field]: '' });
  if (/^v\d\./.test(good)) await refuses(`${name}, of an unknown version`, open, { ...input, [field]: `v9.${good.slice(3)}` });
}
/** AES-GCM as the app does it, for what today's app only still reads. */
async function rawSeal(key, context, plain) {
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const sealed = await crypto.subtle.encrypt({ name: 'AES-GCM', iv, additionalData: te.encode(context) }, key, plain);
  return `v1.${b64(Buffer.concat([iv, new Uint8Array(sealed)]))}`;
}

// Three people. Ids are numbers, as the server's.
const ann = { id: 7, keys: await app.generateUserKeys() };
const bob = { id: 12, keys: await app.generateUserKeys() };
const eve = { id: 31, keys: await app.generateUserKeys() };
const signing = (who) => app.importIdentityPrivateKey(who.keys.private.identityKey);
const between = (me, them) => ({ mine: me.keys.private.encryptionKey, theirs: them.keys.public.encryptionKey });
const people = [ann, bob, eve].map(({ id, keys }) => ({ id, keys }));

const TEXTS = {
  plain: 'Hello Bob',
  empty: '',
  lines: 'One\nTwo\n\n{"id":"not a header"}\n',
  languages: 'Zoë, привет, 今日は, สวัสดี 👨‍👩‍👧‍👦 🏳️‍🌈 \u0000 \u202e',
  long: 'All work and no play. '.repeat(500),
};

// ---------------------------------------------------------------- keys and backups

await opens('encryption key signed by its owner', 'encryptionKey.verify', ann.keys.public, true);
await opens("encryption key with someone else's signature", 'encryptionKey.verify', { ...ann.keys.public, encryptionKeySignature: bob.keys.public.encryptionKeySignature }, false);
await opens('encryption key swapped', 'encryptionKey.verify', { ...ann.keys.public, encryptionKey: eve.keys.public.encryptionKey }, false);
await opens('identity key that is no point', 'encryptionKey.verify', { ...ann.keys.public, identityKey: damaged(ann.keys.public.identityKey) }, false);

const exportKey = b64(crypto.getRandomValues(new Uint8Array(64))).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
const pqKeys = { ...ann.keys, private: { ...ann.keys.private, pq: app.generatePqSecrets() } };
const backup = await app.wrapKeyBackup(exportKey, ann.keys);
await opens('key backup', 'keyBackup.open', { exportKey, backup }, ann.keys);
await opens('key backup with post-quantum keys', 'keyBackup.open', { exportKey, backup: await app.wrapKeyBackup(exportKey, pqKeys) }, pqKeys);
const inBackup = (change) => JSON.stringify({ ...JSON.parse(backup), ...change(JSON.parse(backup)) });
await refuses('key backup, damaged', 'keyBackup.open', { exportKey, backup: inBackup(({ ct }) => ({ ct: damaged(ct) })) });
await refuses('key backup, its nonce damaged', 'keyBackup.open', { exportKey, backup: inBackup(({ iv }) => ({ iv: damaged(iv) })) });
await refuses('key backup of an unknown version', 'keyBackup.open', { exportKey, backup: inBackup(() => ({ v: 2 })) });
await refuses('key backup with another password', 'keyBackup.open', { exportKey: `${exportKey.slice(0, -4)}AAAA`, backup });
await refuses('key backup that is no JSON', 'keyBackup.open', { exportKey, backup: 'null' });

const code = app.generateRecoveryCode();
const recovery = await app.wrapRecoveryBackup(code, ann.keys);
await opens('recovery backup', 'recoveryBackup.open', { code, backup: recovery }, ann.keys);
await opens('recovery backup, the code typed loosely', 'recoveryBackup.open', { code: ` ${code.toLowerCase().replaceAll('-', ' ')}`, backup: recovery }, ann.keys);
await refuses('recovery backup with another code', 'recoveryBackup.open', { code: app.generateRecoveryCode(), backup: recovery });
await refuses('recovery backup opened as a key backup', 'keyBackup.open', { exportKey, backup: recovery });
await has('recovery code proof', 'recoveryCode.auth', { code }, {});
await refuses('recovery code proof of no code', 'recoveryCode.auth', { code: 'ABC' });
for (const [text, result] of [
  ['abcde-fghjk-mnpqr-stvwx-yz012', 'ABCDEFGHJKMNPQRSTVWXYZ012'],
  ['OoIiL lO0I1 00000 00000 00000', '0011110011000000000000000'],
  ['ABCDE-FGHJK-MNPQR-STVWX-YZ01', null],
  ['ABCDE-FGHJK-MNPQR-STVWX-YZ01U', null],
  ['', null],
]) await opens(`recovery code ${JSON.stringify(text)}`, 'recoveryCode.normalize', { text }, result);

const half = ({ id, keys }) => ({ id, identityKey: keys.public.identityKey });
const number = await app.computeSafetyNumber(half(ann), half(bob));
await opens('safety number', 'safetyNumber', { a: half(ann), b: half(bob) }, number);
await opens('safety number from the other side', 'safetyNumber', { a: half(bob), b: half(ann) }, number);

{
  const serverSetup = opaque.server.createSetup();
  const [userIdentifier, password] = ['ann', 'correct horse battery Zoë 🐴'];
  const { clientRegistrationState, registrationRequest } = opaque.client.startRegistration({ password });
  const { registrationResponse } = opaque.server.createRegistrationResponse({ serverSetup, userIdentifier, registrationRequest });
  const made = opaque.client.finishRegistration({ clientRegistrationState, registrationResponse, password });
  const login = { serverSetup, registrationRecord: made.registrationRecord, userIdentifier, password };
  await opens('login', 'opaque.login', login, { exportKey: made.exportKey });
  await refuses('login with a wrong password', 'opaque.login', { ...login, password: 'correct horse battery Zoe 🐴' });
  await refuses('login as someone else', 'opaque.login', { ...login, userIdentifier: 'bob' });
}

// ---------------------------------------------------------------- DMs and notes

const dmKey = await pairKey('dm', between(ann, bob));
const fromAnn = { keys: between(bob, ann), senderId: ann.id, recipientId: bob.id };
const dm = (text, meta) => app.encryptDmMessage(text, dmKey, app.dmContext(ann.id, bob.id), meta);
for (const [kind, text] of Object.entries(TEXTS)) {
  await has(`DM, ${kind}`, 'dm.open', { ...fromAnn, envelope: await dm(text) }, { text });
}
await add('DM, a reply', 'dm.open', { ...fromAnn, envelope: await dm('Yes', { replyTo: 1234 }) }, ({ result }) => result?.sent.replyTo === 1234 && result.sent.editOf === null);
await add('DM, an edit', 'dm.open', { ...fromAnn, envelope: await dm('No', { replyTo: 1234, editOf: 1240 }) }, ({ result }) => result?.sent.editOf === 1240);
const message = await dm(TEXTS.plain);
await has('DM, opened by its sender', 'dm.open', { ...fromAnn, keys: between(ann, bob), envelope: message }, { text: TEXTS.plain });
await refusesDamage('DM', 'dm.open', { ...fromAnn, envelope: message });
await refuses("DM, said to be the other's", 'dm.open', { ...fromAnn, senderId: bob.id, recipientId: ann.id, envelope: message });
await refuses('DM, opened by someone else', 'dm.open', { ...fromAnn, keys: between(eve, ann), envelope: message });
await refuses('DM, its version changed', 'dm.open', { ...fromAnn, envelope: `v1.${message.slice(3)}` });
await refuses("DM, a key that's no point", 'dm.open', { ...fromAnn, keys: { ...fromAnn.keys, theirs: damaged(fromAnn.keys.theirs) }, envelope: message });
const v1 = await app.encryptMessage(TEXTS.languages, dmKey, app.dmContext(ann.id, bob.id));
await opens('DM from before headers', 'dm.open', { ...fromAnn, envelope: v1 }, { text: TEXTS.languages, sent: null });
await refusesDamage('DM from before headers', 'dm.open', { ...fromAnn, envelope: v1 });
const header = { id: 'AAAAAAAAAAAAAAAA', at: 1766534400, r: null, e: null };
for (const [what, plain] of Object.entries({
  'no header': 'Hello',
  'a header that is no JSON': 'Hello\nBob',
  'a short id': `${JSON.stringify({ ...header, id: 'AAAA' })}\nHello`,
  'a time with a fraction': `${JSON.stringify({ ...header, at: 1.5 })}\nHello`,
  'a reply that is text': `${JSON.stringify({ ...header, r: '5' })}\nHello`,
  'a field missing': `${JSON.stringify({ ...header, e: undefined })}\nHello`,
})) {
  const sealed = await rawSeal(dmKey, `${app.dmContext(ann.id, bob.id)}|v2`, te.encode(plain));
  await refuses(`DM with ${what}`, 'dm.open', { ...fromAnn, envelope: `v2.${sealed.slice(3)}` });
}

const own = between(ann, ann);
const note = { purpose: 'notes', keys: own, senderId: ann.id, recipientId: ann.id };
note.envelope = await app.encryptDmMessage('Milk', await pairKey('notes', own), app.dmContext(ann.id, ann.id));
await has('note', 'dm.open', note, { text: 'Milk' });
await refuses('note, opened as a DM', 'dm.open', { ...note, purpose: 'dm' });

const AT = 1766534400;
const sent = { id: 'abcdefghijklmnop', at: AT, replyTo: null, editOf: null };
const row = { id: 5, parent_message_id: null, edited: 0, timestamp: AT, edited_at: null };
for (const [what, s, r, now, misplaced] of [
  ['fits', sent, row, null, false],
  ['has no header', null, row, null, false],
  ['at the limit', sent, { ...row, timestamp: AT + 900 }, null, false],
  ['too late', sent, { ...row, timestamp: AT + 901 }, null, true],
  ['too early', sent, { ...row, timestamp: AT - 901 }, null, true],
  ['answers another', { ...sent, replyTo: 3 }, { ...row, parent_message_id: 4 }, null, true],
  ['answers this one', { ...sent, replyTo: 3 }, { ...row, parent_message_id: 3 }, null, false],
  ['an original shown as an edit', sent, { ...row, edited: 1, edited_at: AT }, null, true],
  ['its own edit', { ...sent, editOf: 5 }, { ...row, edited: 1, timestamp: 1, edited_at: AT }, null, false],
  ["another's edit", { ...sent, editOf: 6 }, { ...row, edited: 1, edited_at: AT }, null, true],
  ['an edit just heard of', { ...sent, editOf: 5 }, { ...row, edited: 1 }, AT + 5, false],
  ['an old edit just heard of', { ...sent, editOf: 5 }, { ...row, edited: 1 }, AT + 5000, true],
]) await opens(`message in its place: ${what}`, 'message.misplaced', { sent: s, row: r, now }, misplaced);
await opens('messages delivered twice', 'message.repeated', { rows: [{ id: 1, sent_id: 'a' }, { id: 2 }, { id: 3, sent_id: 'a' }, { id: 4, sent_id: 'b' }, { id: 1, sent_id: 'a' }] },
  [{ id: 1, sent_id: 'a' }, { id: 2 }, { id: 3, sent_id: 'a', misplaced: true }, { id: 4, sent_id: 'b' }, { id: 1, sent_id: 'a' }]);

const reaction = { keys: between(ann, bob), messageId: 99, reactorId: bob.id, senderId: ann.id, recipientId: bob.id };
const reactionContext = app.reactionContext(99, bob.id, ann.id, bob.id);
for (const emoji of ['👍', '👨‍👩‍👧‍👦', 'custom:12', 'x'.repeat(app.REACTION_PLAINTEXT_BYTES)]) {
  await opens(`reaction ${emoji.slice(0, 12)}`, 'reaction.open', { ...reaction, envelope: await app.encryptReaction(emoji, dmKey, reactionContext) }, emoji);
}
for (const size of [64, 256]) {
  const padded = new Uint8Array(size);
  padded.set(te.encode('🎉'));
  await opens(`reaction of ${size} bytes, from older apps`, 'reaction.open', { ...reaction, envelope: await rawSeal(dmKey, reactionContext, padded) }, '🎉');
}
reaction.envelope = await app.encryptReaction('👍', dmKey, reactionContext);
await refusesDamage('reaction', 'reaction.open', reaction);
await refuses('reaction on another message', 'reaction.open', { ...reaction, messageId: 98 });
await refuses("reaction said to be the other's", 'reaction.open', { ...reaction, reactorId: ann.id });
await refuses('reaction of nothing', 'reaction.open', { ...reaction, envelope: await rawSeal(dmKey, reactionContext, new Uint8Array(512)) });

const callKey = app.generateCallKey();
const call = { keys: between(bob, ann), callId: 'c0ffee', callerId: ann.id, calleeId: bob.id };
const callContext = app.callKeyContext('c0ffee', ann.id, bob.id);
call.envelope = await app.encryptCallKey(callKey, dmKey, callContext);
await opens('call key', 'callKey.open', call, b64(callKey));
await refusesDamage('call key', 'callKey.open', call);
await refuses('call key of another call', 'callKey.open', { ...call, callId: 'c0ffef' });
await refuses('call key, the roles swapped', 'callKey.open', { ...call, callerId: bob.id, calleeId: ann.id });
await refuses('call key too short', 'callKey.open', { ...call, envelope: await app.encryptMessage(b64(callKey.slice(1)), dmKey, callContext) });

const dictionaryKey = await pairKey('dictionary', own);
const words = ['Voicaw', 'naïve', 'รัก', ...Array.from({ length: 200 }, (_, i) => `word${i}`)];
const dictionary = { keys: own, userId: ann.id, envelope: await app.encryptDictionary(words, dictionaryKey, ann.id) };
await opens('dictionary', 'dictionary.open', dictionary, words);
await opens('dictionary, empty', 'dictionary.open', { ...dictionary, envelope: await app.encryptDictionary([], dictionaryKey, ann.id) }, []);
await refusesDamage('dictionary', 'dictionary.open', dictionary);
await refuses("dictionary said to be another account's", 'dictionary.open', { ...dictionary, userId: bob.id });

const usageKey = await pairKey('emojiUsage', own);
const usage = { keys: own, userId: ann.id };
await opens('emoji usage', 'emojiUsage.open', { ...usage, envelope: await app.encryptEmojiUsage({ smile: 5, 'custom:3': 2 }, 3, usageKey, ann.id, { heart: 1 }) },
  { counts: { smile: 5, 'custom:3': 2 }, reactions: { heart: 1 }, tone: 3 });
await opens('emoji usage without a skin tone', 'emojiUsage.open', { ...usage, envelope: await app.encryptEmojiUsage({}, undefined, usageKey, ann.id) }, { counts: {}, reactions: {}, tone: null });
await opens('emoji usage with odd values', 'emojiUsage.open', {
  ...usage, envelope: await rawSeal(usageKey, app.emojiUsageContext(ann.id), te.encode('{"v":1,"counts":{"a":1,"b":-1,"c":"2","d":1.5},"tone":9}')),
}, { counts: { a: 1 }, reactions: {}, tone: null });
await add('emoji usage, more than fits', 'emojiUsage.open', {
  ...usage, envelope: await app.encryptEmojiUsage(Object.fromEntries(Array.from({ length: 900 }, (_, i) => [`emoji-number-${i}`, i + 1])), 0, usageKey, ann.id),
}, ({ result }) => result?.counts['emoji-number-899'] === 900 && !result.counts['emoji-number-0']);

// ---------------------------------------------------------------- group DMs

const GROUP = '6f1c2f1e-3b0a-4d55-9f0e-2b7a5e1d9c44';
const identities = Object.fromEntries([ann, bob, eve].map(({ id, keys }) => [id, keys.public.identityKey]));
async function log(...changes) {
  const entries = [];
  let prev = null;
  for (const [seq, { by, signer = by, ...change }] of changes.entries()) {
    const record = app.makeRecord({ groupId: GROUP, seq, prev, actor: by.id, at: AT + seq, ...change });
    const signature = await app.signRecord(record, await signing(signer));
    entries.push({ seq, record, signature });
    prev = await app.entryHash(record, signature);
  }
  return { groupId: GROUP, entries };
}
const create = { by: ann, type: 'create', targetIdentityKey: identities[ann.id] };
const adds = (by, who, more) => ({ by, type: 'add', target: who.id, targetIdentityKey: identities[who.id], ...more });
const removes = (by, who) => ({ by, type: 'remove', target: who.id });
const leaves = (who) => ({ by: who, type: 'leave', target: who.id });
const history = await log(create, adds(ann, bob), adds(bob, eve), removes(ann, eve), adds(bob, eve), leaves(ann));
await has('group log', 'groupLog.verify', history, { ownerId: null, nextSeq: 6, members: [[bob.id, identities[bob.id]], [eve.id, identities[eve.id]]] });
await has('group log, only its creation', 'groupLog.verify', await log(create), { ownerId: ann.id, nextSeq: 1 });
await refuses('group log, empty', 'groupLog.verify', { groupId: GROUP, entries: [] });
await refuses('group log of another group', 'groupLog.verify', { ...history, groupId: 'another' });
await refuses('group log, an entry missing', 'groupLog.verify', { ...history, entries: history.entries.toSpliced(3, 1) });
await refuses('group log, entries swapped', 'groupLog.verify', { ...history, entries: history.entries.with(1, history.entries[2]).with(2, history.entries[1]) });
await refuses('group log, a record changed', 'groupLog.verify', { ...history, entries: history.entries.with(1, { ...history.entries[1], record: history.entries[1].record.replace(`${AT + 1}`, `${AT + 2}`) }) });
await refuses('group log, a signature damaged', 'groupLog.verify', { ...history, entries: history.entries.with(5, { ...history.entries[5], signature: damaged(history.entries[5].signature) }) });
await refuses('group log, removed by someone not the owner', 'groupLog.verify', await log(create, adds(ann, bob), adds(ann, eve), removes(bob, eve)));
await refuses('group log, the owner removed', 'groupLog.verify', await log(create, adds(ann, bob), removes(ann, ann)));
await refuses('group log, added by an outsider', 'groupLog.verify', await log(create, adds(eve, bob)));
await refuses('group log, added twice', 'groupLog.verify', await log(create, adds(ann, bob), adds(ann, bob)));
await refuses("group log, signed with another's key", 'groupLog.verify', await log(create, adds(ann, bob, { signer: eve })));
await refuses('group log, someone else made to leave', 'groupLog.verify', await log(create, adds(ann, bob), { by: ann, type: 'leave', target: bob.id }));
await refuses('group log, an unknown change', 'groupLog.verify', await log(create, { by: ann, type: 'promote', target: ann.id }));
await refuses('group log, created twice', 'groupLog.verify', await log(create, create));
const crowd = (count) => log(create, ...Array.from({ length: count }, (_, i) => adds(ann, bob, { target: 100 + i })));
await has('group log, as many as a group holds', 'groupLog.verify', await crowd(app.MAX_GROUP_MEMBERS - 1), { nextSeq: app.MAX_GROUP_MEMBERS });
await refuses('group log, one too many', 'groupLog.verify', await crowd(app.MAX_GROUP_MEMBERS));

const epochKey = app.generateGroupKey();
const key = b64(epochKey);
const sealing = await groupKey(key);
const wrapped = { keys: between(bob, ann), groupId: GROUP, epoch: 3, logSeq: 2, creatorId: ann.id, memberId: bob.id, probe: await app.encryptMessage('It opens', sealing, 'probe') };
wrapped.envelope = await app.wrapGroupKey(epochKey, await app.importEncryptionPrivateKey(ann.keys.private.encryptionKey), bob.keys.public.encryptionKey, app.groupKeyContext(GROUP, 3, 2, ann.id, bob.id));
await opens('group key', 'groupKey.unwrap', wrapped, 'It opens');
await refusesDamage('group key', 'groupKey.unwrap', wrapped);
await refuses('group key of another epoch', 'groupKey.unwrap', { ...wrapped, epoch: 4 });
await refuses('group key of another membership', 'groupKey.unwrap', { ...wrapped, logSeq: 3 });
await refuses("group key, another member's copy", 'groupKey.unwrap', { ...wrapped, memberId: eve.id });

const inGroup = { key, groupId: GROUP, epoch: 3 };
const signed = { ...inGroup, senderId: ann.id, replyTo: null, editOf: null, identityKey: identities[ann.id] };
const groupContext = app.groupMessageContext(GROUP, 3, ann.id);
const says = async (text, meta = {}) => app.encryptGroupChatMessage(text, sealing, groupContext, await signing(ann), app.messageSignatureContext({ groupId: GROUP, epoch: 3, senderId: ann.id, ...meta }), meta);
for (const [kind, text] of Object.entries(TEXTS)) await has(`group message, ${kind}`, 'groupMessage.open', { ...signed, envelope: await says(text) }, { text, signed: true, verified: true });
const groupMessage = { ...signed, envelope: await says('Hello all') };
await has('group message, an edit of a reply', 'groupMessage.open', { ...signed, replyTo: 8, editOf: 9, envelope: await says('Hello', { replyTo: 8, editOf: 9 }) }, { verified: true });
await has('group message, moved to another reply', 'groupMessage.open', { ...groupMessage, replyTo: 8 }, { verified: false });
await has("group message, another's key", 'groupMessage.open', { ...groupMessage, identityKey: identities[eve.id] }, { verified: false });
await has('group message, no key to check against', 'groupMessage.open', { ...groupMessage, identityKey: null }, { verified: null });
await refusesDamage('group message', 'groupMessage.open', groupMessage);
await refuses("group message, said to be another's", 'groupMessage.open', { ...groupMessage, senderId: bob.id });
await refuses('group message, of another epoch', 'groupMessage.open', { ...groupMessage, epoch: 4 });
await refuses('group message, its version changed', 'groupMessage.open', { ...groupMessage, envelope: `v2.${groupMessage.envelope.slice(3)}` });
const signatureContext = app.messageSignatureContext({ groupId: GROUP, epoch: 3, senderId: ann.id });
await opens('group message from before headers', 'groupMessage.open', { ...signed, envelope: await app.encryptGroupMessage('Old', sealing, groupContext, await signing(ann), signatureContext) }, { text: 'Old', signed: true, verified: true, sent: null });
await opens('group message from before signing', 'groupMessage.open', { ...signed, envelope: await app.encryptMessage('Older', sealing, groupContext) }, { text: 'Older', signed: false, verified: false, sent: null });

const reacts = { ...inGroup, messageId: 41, reactorId: bob.id, identityKey: identities[bob.id] };
const reactContext = app.groupReactionContext(GROUP, 41, bob.id);
const reactSignature = app.reactionSignatureContext({ groupId: GROUP, epoch: 3, messageId: 41, reactorId: bob.id });
reacts.envelope = await app.encryptGroupReaction('🎉', sealing, reactContext, await signing(bob), reactSignature);
await opens('group reaction', 'groupReaction.open', reacts, { emoji: '🎉', signed: true, verified: true });
await opens("group reaction, another's key", 'groupReaction.open', { ...reacts, identityKey: identities[eve.id] }, { emoji: '🎉', signed: true, verified: false });
await opens('group reaction from before signing', 'groupReaction.open', { ...reacts, envelope: await app.encryptReaction('🎉', sealing, reactContext) }, { emoji: '🎉', signed: false, verified: false });
await refusesDamage('group reaction', 'groupReaction.open', reacts);
await refuses('group reaction on another message', 'groupReaction.open', { ...reacts, messageId: 42 });

const groupCall = { ...inGroup, callId: 'c0ffee', callerId: ann.id, identityKey: identities[ann.id] };
const groupCallContext = app.groupCallKeyContext('c0ffee', GROUP, 3, ann.id);
groupCall.envelope = await app.encryptGroupCallKey(callKey, sealing, groupCallContext, await signing(ann), app.callKeySignatureContext({ callId: 'c0ffee', groupId: GROUP, epoch: 3, callerId: ann.id }));
await opens('group call key', 'groupCallKey.open', groupCall, b64(callKey));
await refusesDamage('group call key', 'groupCallKey.open', groupCall);
await refuses("group call key, another's signature", 'groupCallKey.open', { ...groupCall, identityKey: identities[bob.id] });
await refuses('group call key, nobody to check against', 'groupCallKey.open', { ...groupCall, identityKey: null });
await refuses('group call key, unsigned', 'groupCallKey.open', { ...groupCall, envelope: await app.encryptMessage(b64(callKey), sealing, groupCallContext) });

const image = crypto.getRandomValues(new Uint8Array(3000));
const { picture, data: pictureData } = await app.encryptGroupPicture(image, GROUP);
const groupPicture = { groupId: GROUP, picture, data: pictureData };
await opens('group picture', 'groupPicture.open', groupPicture, b64(image));
await refusesDamage('group picture', 'groupPicture.open', groupPicture, 'data');
await refuses('group picture of another group', 'groupPicture.open', { ...groupPicture, groupId: 'another' });
await refuses("group picture, an id that's no id", 'groupPicture.open', { ...groupPicture, picture: { ...picture, id: '../x' } });

const named = { ...inGroup, identityKeys: identities };
const name = { groupId: GROUP, version: 2, renamerId: bob.id, name: 'Zoë’s 🎉 party', at: AT };
const nameSigned = await app.signGroupName(name, await signing(bob));
named.envelope = await app.sealGroupName(nameSigned, sealing, GROUP, 3);
const nameResult = { name: name.name, version: 2, renamerId: bob.id, initial: false, at: AT, picture: null, change: 'name' };
await opens('group name', 'groupName.open', named, nameResult);
await opens('group name with a picture', 'groupName.open', { ...named, envelope: await app.sealGroupName(await app.signGroupName({ ...name, picture, change: 'picture' }, await signing(bob)), sealing, GROUP, 3) },
  { ...nameResult, picture, change: 'picture' });
await opens('group name, the first', 'groupName.open', { ...named, envelope: await app.sealGroupName(await app.signGroupName({ ...name, version: 1, initial: true }, await signing(bob)), sealing, GROUP, 3) },
  { ...nameResult, version: 1, initial: true });
{
  // As apps from before pictures made them: 512 bytes, without `picture` and `change`.
  const record = new Uint8Array(512);
  record.set(te.encode(JSON.stringify({ v: 1, group: GROUP, version: 1, renamer: bob.id, name: 'Old name', initial: false, at: AT })));
  const signature = new Uint8Array(await crypto.subtle.sign({ name: 'ECDSA', hash: 'SHA-256' }, await signing(bob), Buffer.concat([te.encode('voicaw/group-name-sig/v1\n'), record])));
  await opens('group name from before pictures', 'groupName.open', { ...named, envelope: await app.sealGroupName({ record, signature }, sealing, GROUP, 3) }, { ...nameResult, version: 1, name: 'Old name' });
}
await refusesDamage('group name', 'groupName.open', named);
await refuses('group name of another epoch', 'groupName.open', { ...named, epoch: 4 });
await refuses('group name by someone not in the log', 'groupName.open', { ...named, identityKeys: { [ann.id]: identities[ann.id] } });
await refuses("group name with another's signature", 'groupName.open', { ...named, identityKeys: { ...identities, [bob.id]: identities[eve.id] } });
await refuses('group name of another group', 'groupName.open', { ...named, envelope: await app.sealGroupName(await app.signGroupName({ ...name, groupId: 'another' }, await signing(bob)), sealing, GROUP, 3) });
for (const [given, cleaned] of [['  a\u0007b\n ', 'ab'], ['👍'.repeat(101), '👍'.repeat(100)], [`${'a'.repeat(99)} b`, 'a'.repeat(99)], ['\u00a0x\u3000', 'x'], ['', '']]) {
  await opens(`group name cleaned: ${JSON.stringify(given.slice(0, 12))}`, 'groupName.clean', { name: given }, cleaned);
}

// ---------------------------------------------------------------- link previews

for (const text of [
  'https://a.example', 'HTTPS://A.example/B, and (http://b.example/x_(y)), **http://c.example/**', 'ahttps://a.example/x',
  '`https://a.example` ||https://b.example|| <https://c.example> ![x](https://d.example/a.png) [x](https://e.example/a)',
  '```\nhttps://a.example\n``` https://b.example/`x', 'https://a.example/ü?q=ü#ü https://пример.example https://a.example:443/../x',
  'https:// http://[::1 https://a b.example', Array.from({ length: 8 }, (_, i) => `https://a.example/${i % 6}`).join(' '),
  'https://a.example/x...?! https://a.example/x', 'https://a.example\u00a0https://b.example\u3000https://c.example\ufeffd https://d.example/\u0085x',
  'https://a.example/"x" https://b.example/\'x\'', 'https://1.2.3 https://0x7f.1/a https://a..example', '',
]) await opens(`links in ${JSON.stringify(text.slice(0, 40))}`, 'links.in', { text }, app.linksIn(text));

const text = 'See https://example.com/a and https://example.com/b?x=1#y';
const embeds = [
  { type: 'article', url: 'https://example.com/a', title: 'A “title”', description: 'About 今日', color: 0xff8800, provider: { name: 'Example' }, thumbnail: { url: 'https://example.com/a.png', width: 100, height: 50 } },
  { type: 'image', url: 'https://example.com/b?x=1#y', image: { url: 'https://example.com/b.png', width: 0, height: 1.5 }, extra: 'dropped' },
];
const shown = [embeds[0], { type: 'image', url: 'https://example.com/b?x=1#y', image: { url: 'https://example.com/b.png' } }];
const content = await dm(text);
const previewContext = app.dmPreviewsContext(50, ann.id, bob.id);
const previews = { ...fromAnn, messageId: 50, content, text, envelope: await app.sealDmPreviews(embeds, content, dmKey, previewContext) };
await opens('link previews', 'dmPreviews.open', previews, shown);
await opens('link previews of an older text', 'dmPreviews.open', { ...previews, content: message }, null);
await opens('link previews of another message', 'dmPreviews.open', { ...previews, messageId: 51 }, null);
await opens("link previews for links that aren't there", 'dmPreviews.open', { ...previews, text: 'See https://example.com/a' }, [embeds[0]]);
await opens('link previews, damaged', 'dmPreviews.open', { ...previews, envelope: damaged(previews.envelope) }, null);
const odd = [
  { type: 'link', url: 'javascript:alert(1)', title: 'x' },
  { type: 'rich', url: 'https://example.com/a', title: 'unknown type' },
  { type: 'link', url: 'https://example.com/a' },
  { type: 'link', url: 'https://example.com/a', title: 't'.repeat(300), color: -1, image: { url: 'data:image/png;base64,AA' } },
  { type: 'link', url: 'https://example.com/a', title: 'again' },
];
await opens('link previews with odd fields', 'dmPreviews.open', { ...previews, envelope: await app.sealDmPreviews(odd, content, dmKey, previewContext) }, [{ type: 'link', url: 'https://example.com/a', title: 't'.repeat(256) }]);
const groupContent = groupMessage.envelope;
const groupPreviews = { ...inGroup, messageId: 60, senderId: ann.id, identityKey: identities[ann.id], content: groupContent, text };
const sealPreviews = async (who) => app.sealGroupPreviews(embeds, groupContent, sealing, app.groupPreviewsContext(GROUP, 3, 60, ann.id), await signing(who), app.groupPreviewsSignatureContext(GROUP, 3, 60, ann.id));
await opens('group link previews', 'groupPreviews.open', { ...groupPreviews, envelope: await sealPreviews(ann) }, shown);
await opens("group link previews signed by another member", 'groupPreviews.open', { ...groupPreviews, envelope: await sealPreviews(eve) }, null);

// ---------------------------------------------------------------- attachments

const blob = (data) => new Blob([data]);
const stored = async (b) => b64(await b.arrayBuffer());
/** Bytes that aren't all alike, without keeping them in the JSON. */
const pattern = (size) => Uint8Array.from({ length: size }, (_, i) => (i * 31 + (i >> 8)) & 255);
const still = crypto.getRandomValues(new Uint8Array(500));
{
  const old = await app.encryptAttachment(blob(image), blob(still));
  const v1File = { key: old.key, data: await stored(old.blob) };
  const thumbnail = { key: old.key, data: await stored(old.thumbnail) };
  await opens('attachment, v1', 'attachment.openV1', v1File, b64(image));
  await refusesDamage('attachment, v1', 'attachment.openV1', v1File, 'data');
  await opens('attachment, v1 thumbnail', 'attachment.openThumbnail', thumbnail, b64(still));
  await refuses('attachment, v1 file as its thumbnail', 'attachment.openThumbnail', v1File);
}
for (const size of [0, 1, 1000]) {
  const made = await app.encryptChunkedAttachment(blob(pattern(size)), blob(still));
  const file = { key: made.key, nonce: made.nonce, size, data: await stored(made.blob) };
  await opens(`attachment of ${size} bytes`, 'attachment.open', file, sha256(pattern(size)));
  await refuses(`attachment of ${size} bytes, damaged`, 'attachment.open', { ...file, data: damaged(file.data) });
  await refuses(`attachment of ${size} bytes, said to be bigger`, 'attachment.open', { ...file, size: size + 1 });
  const poster = { key: made.key, data: await stored(made.poster) };
  await opens(`attachment of ${size} bytes, its poster`, 'attachment.openPoster', poster, b64(still));
  await refuses(`attachment of ${size} bytes, itself as its poster`, 'attachment.openPoster', { ...poster, data: file.data });
}
const size = 2 * app.CHUNK_SIZE + 10;
const big = await app.encryptChunkedAttachment(blob(pattern(size)));
writeFileSync(new URL(`data/${FILE}`, import.meta.url), new Uint8Array(await big.blob.arrayBuffer()));
const bigFile = { key: big.key, nonce: big.nonce, size, file: FILE };
await opens('attachment in three pieces', 'attachment.open', bigFile, sha256(pattern(size)));
await refuses('attachment in three pieces, cut to two', 'attachment.openRange', { ...bigFile, size: 2 * app.CHUNK_SIZE, start: 0, end: 2 * app.CHUNK_SIZE - 1 });
for (const [start, end] of [[0, 0], [app.CHUNK_SIZE - 1, app.CHUNK_SIZE], [app.CHUNK_SIZE, app.CHUNK_SIZE + 5], [size - 1, size - 1]]) {
  await has(`attachment, bytes ${start} to ${end}`, 'attachment.openRange', { ...bigFile, start, end }, { range: app.encryptedRange(start, end, size) });
}

const FILE_URL = 'https://files.example/uploads/abc_DEF-1.bin';
const ref = { key: big.key, nonce: big.nonce, type: 'video/mp4', size };
const urls = {
  'a video': app.buildAttachmentUrl(FILE_URL, { ...ref, width: 1920, height: 1080, duration: 61.26, poster: 'poster-1.bin' }),
  'a spoiler': app.buildAttachmentUrl(FILE_URL, { ...ref, type: 'image/png', width: 3, height: 4, spoiler: true }),
  'a voice message': app.buildAttachmentUrl(FILE_URL, { ...ref, type: 'audio/webm;codecs=opus', duration: 3, waveform: pattern(64) }),
  'a PDF': app.buildAttachmentUrl(FILE_URL, { ...ref, type: 'application/pdf', pages: 12 }),
  'v1': app.buildAttachmentUrl(FILE_URL, { key: big.key, type: 'image/jpeg', size: 5, width: 1, height: 2, poster: 'thumb.bin' }),
  'a page as a picture': app.buildAttachmentUrl(FILE_URL, { ...ref, type: 'image/svg+xml' }),
  'a type with spaces and signs': app.buildAttachmentUrl(FILE_URL, { ...ref, type: 'Text/Plain; charset="a&b=c"' }),
};
for (const [what, url] of Object.entries(urls)) await has(`attachment address of ${what}`, 'attachment.parseUrl', { url }, { fileUrl: FILE_URL, key: big.key });
await has('attachment address, a poster elsewhere', 'attachment.parseUrl', { url: urls['a video'].replace('poster-1.bin', '..%2Fx.bin') }, { posterUrl: null });
await has('attachment address, only a width', 'attachment.parseUrl', { url: urls['a video'].replace('&h=1080', '&h=0') }, { width: null, height: null });
for (const [what, url] of Object.entries({
  'no key': `${FILE_URL}#v=2`, 'a plain address': FILE_URL, 'an unknown version': urls.v1.replace('v=1', 'v=3'), 'a bad nonce': urls['a video'].replace(/&n=[^&]+/, '&n=abc'), 'no size': urls['a video'].replace(/&s=\d+/, ''),
})) await opens(`attachment address with ${what}`, 'attachment.parseUrl', { url }, null);

// ---------------------------------------------------------------- post-quantum

const { pq } = pqKeys.private;
const published = await app.pqPublicKeys(pq);
const pqKeysSignature = await app.signPqKeys(published, await signing(ann));
const pqPublic = { identityKey: identities[ann.id], ...published, pqKeysSignature };
await opens('post-quantum public keys', 'pqKeys.public', { secrets: pq }, published);
await opens('post-quantum keys signed by their owner', 'pqKeys.verify', pqPublic, true);
await opens("post-quantum keys signed by someone else", 'pqKeys.verify', { ...pqPublic, identityKey: identities[bob.id] }, false);
await opens('post-quantum keys, one cut short', 'pqKeys.verify', { ...pqPublic, sigKeyHash: b64(new Uint8Array(31)) }, false);
await opens('post-quantum secrets in a backup', 'pqKeys.in', { userKeys: pqKeys }, pq);
await opens('no post-quantum secrets in a backup', 'pqKeys.in', { userKeys: ann.keys }, null);
await refuses('post-quantum secrets of an unknown version', 'pqKeys.in', { userKeys: { private: { pq: { ...pq, v: 2 } } } });
await refuses('post-quantum secrets, a seed cut short', 'pqKeys.in', { userKeys: { private: { pq: { ...pq, kemSeed: pq.selfSecret } } } });
await opens('ML-KEM key hash', 'kemKey.hash', { kemKey: published.kemKey }, await app.kemKeyHash(published.kemKey));
for (const [what, purpose] of Object.entries(app.SELF_KEY_PURPOSES)) {
  const envelope = await app.encryptMessage('Only mine', await app.deriveSelfKey(pq.selfSecret, purpose), 'probe');
  await opens(`own key for ${what}`, 'selfKey.open', { selfSecret: pq.selfSecret, purpose, envelope }, 'Only mine');
}
await refuses('own key for something unknown', 'selfKey.open', { selfSecret: pq.selfSecret, purpose: 'voicaw/notes-key/v1', envelope: message });
const epoch = { userA: bob.id, userB: ann.id, epoch: 2, creatorId: bob.id, memberId: ann.id };
const hybrid = { keys: between(ann, bob), myEncryptionKey: ann.keys.public.encryptionKey, kemSeed: pq.kemSeed, ...epoch };
hybrid.envelope = await app.wrapKeyHybrid(epochKey, {
  myEncryptionPrivateKey: await app.importEncryptionPrivateKey(bob.keys.private.encryptionKey), myEncryptionKey: bob.keys.public.encryptionKey,
  memberEncryptionKey: ann.keys.public.encryptionKey, memberKemKey: published.kemKey,
  context: app.dmEpochKeyContext(epoch.userA, epoch.userB, epoch.epoch, epoch.creatorId, epoch.memberId),
});
await opens('hybrid key', 'hybridKey.unwrap', hybrid, key);
await refusesDamage('hybrid key', 'hybridKey.unwrap', hybrid);
await refuses('hybrid key of another epoch', 'hybridKey.unwrap', { ...hybrid, epoch: 3 });
await refuses('hybrid key with another seed', 'hybridKey.unwrap', { ...hybrid, kemSeed: app.generatePqSecrets().kemSeed });
await refuses('hybrid key said to be from someone else', 'hybridKey.unwrap', { ...hybrid, keys: between(ann, eve) });

const lines = cases.map((c) => JSON.stringify(c));
writeFileSync(OUT, `{"sources":${JSON.stringify(sourcesHash())},"people":${JSON.stringify(people)},"cases":[\n${lines.join(',\n')}\n]}\n`);
console.log(`crypto.json made again: ${cases.length} cases`);
