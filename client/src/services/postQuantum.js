import { ml_kem768 } from '@noble/post-quantum/ml-kem.js';
import { ml_dsa65 } from '@noble/post-quantum/ml-dsa.js';
import { fromBase64, toBase64 } from './encryptionService';

// Post-quantum keys and key wrapping (docs/post-quantum.md). Nothing in the app uses this yet.
//
// The only file that imports the ML-KEM / ML-DSA library, so it can be swapped for WebCrypto's
// once browsers have it (the seeds here are the "raw-seed" format WebCrypto imports).
//
// Everything is hybrid: a wrapped key is only open to someone who breaks both P-256 and
// ML-KEM-768. For that to hold, the secrets here must be random. Never derive one from a P-256
// key, or store or send one protected only by P-256: a quantum computer gets a P-256 private key
// from its public key, and everything derived from it.

const te = new TextEncoder();

const PQ_KEYS_CONTEXT = 'voicaw/pq-keys/v1';
const KEM_KEY_HASH_CONTEXT = 'voicaw/kem-key-hash/v1';
const HYBRID_WRAP_CONTEXT = 'voicaw/hybrid-wrap/v1';
const DM_EPOCH_KEY_CONTEXT = 'voicaw/dm-epoch-key/v1';

export const KEM_SEED_BYTES = 64;
export const KEM_KEY_BYTES = 1184;
export const KEM_CIPHERTEXT_BYTES = 1088;
const SELF_SECRET_BYTES = 32;
const SIG_SEED_BYTES = 32;
const HASH_BYTES = 32;
const WRAPPED_KEY_BYTES = 32;
const IV_BYTES = 12;
const TAG_BYTES = 16;
const P256_KEY_BYTES = 65;

export const HYBRID_WRAP_PREFIX = 'v2.';
const HYBRID_WRAP_BYTES = KEM_CIPHERTEXT_BYTES + IV_BYTES + WRAPPED_KEY_BYTES + TAG_BYTES;
// Every hybrid envelope is exactly this long (the server can check it).
export const HYBRID_WRAP_LENGTH = HYBRID_WRAP_PREFIX.length + Math.ceil(HYBRID_WRAP_BYTES / 3) * 4;

const ECDSA = { name: 'ECDSA', namedCurve: 'P-256' };
const ECDH = { name: 'ECDH', namedCurve: 'P-256' };
const SIGN = { name: 'ECDSA', hash: 'SHA-256' };
const AES_GCM = { name: 'AES-GCM', length: 256 };

function concat(...parts) {
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let offset = 0;
  for (const p of parts) {
    out.set(p, offset);
    offset += p.length;
  }
  return out;
}

async function sha256(bytes) {
  return new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
}

// base64 -> bytes, refusing any other length.
function bytesOf(b64, length, what) {
  const bytes = typeof b64 === 'string' ? fromBase64(b64) : null;
  if (bytes?.length !== length) throw new Error(`Invalid ${what}`);
  return bytes;
}

// A non-extractable AES-GCM key from `secret`, bound to `info`.
async function aesKeyFrom(secret, info) {
  const material = await crypto.subtle.importKey('raw', secret, 'HKDF', false, ['deriveKey']);
  return crypto.subtle.deriveKey(
    { name: 'HKDF', hash: 'SHA-256', salt: new Uint8Array(32), info: te.encode(info) },
    material,
    AES_GCM,
    false,
    ['encrypt', 'decrypt']
  );
}

// ---------------------------------------------------------------- account keys

// An account's post-quantum secrets, base64: `kemSeed` (its ML-KEM-768 key pair), `selfSecret`
// (what only you read: deriveSelfKey) and `sigSeed` (an ML-DSA-65 key pair, not used yet). They
// belong in the key backups as `private.pq`: apps from before them re-encrypt `private` whole,
// so changing the password there keeps them. Only seeds, so a backup stays small.
export function generatePqSecrets() {
  const random = (length) => toBase64(crypto.getRandomValues(new Uint8Array(length)));
  return {
    v: 1,
    kemSeed: random(KEM_SEED_BYTES),
    selfSecret: random(SELF_SECRET_BYTES),
    sigSeed: random(SIG_SEED_BYTES),
  };
}

// The secrets in an opened key backup, or null if the account has none yet. Throws if they're
// there but not usable, so an account is never taken for one that hasn't upgraded.
export function pqSecretsIn(userKeys) {
  const pq = userKeys.private.pq;
  if (pq === undefined) return null;
  if (pq?.v !== 1) throw new Error('Unsupported post-quantum keys');
  bytesOf(pq.kemSeed, KEM_SEED_BYTES, 'ML-KEM seed');
  bytesOf(pq.selfSecret, SELF_SECRET_BYTES, 'self secret');
  bytesOf(pq.sigSeed, SIG_SEED_BYTES, 'ML-DSA seed');
  return pq;
}

// What's published for them: { kemKey, sigKeyHash } (base64). The ML-DSA key is only published
// as its hash for now: enough for contacts to remember which one is yours.
export async function pqPublicKeys(secrets) {
  const kemKey = ml_kem768.keygen(bytesOf(secrets.kemSeed, KEM_SEED_BYTES, 'ML-KEM seed')).publicKey;
  const sigKey = ml_dsa65.keygen(bytesOf(secrets.sigSeed, SIG_SEED_BYTES, 'ML-DSA seed')).publicKey;
  return { kemKey: toBase64(kemKey), sigKeyHash: toBase64(await sha256(sigKey)) };
}

function pqKeysSignedData({ kemKey, sigKeyHash }) {
  return te.encode(`${PQ_KEYS_CONTEXT}\n${kemKey}\n${sigKeyHash}`);
}

// Signed by the identity key, like the encryption key, so safety numbers stay the same. -> base64
export async function signPqKeys(pqKeys, identityPrivateKey) {
  return toBase64(await crypto.subtle.sign(SIGN, identityPrivateKey, pqKeysSignedData(pqKeys)));
}

// True if `kemKey` and `sigKeyHash` are well formed and `identityKey` signed them.
export async function verifyPqKeys({ identityKey, kemKey, sigKeyHash, pqKeysSignature }) {
  try {
    bytesOf(kemKey, KEM_KEY_BYTES, 'ML-KEM key');
    bytesOf(sigKeyHash, HASH_BYTES, 'ML-DSA key hash');
    const key = await crypto.subtle.importKey('raw', fromBase64(identityKey), ECDSA, false, ['verify']);
    return await crypto.subtle.verify(SIGN, key, fromBase64(pqKeysSignature), pqKeysSignedData({ kemKey, sigKeyHash }));
  } catch {
    return false;
  }
}

// A short hash of an ML-KEM key (22 characters), for the encrypted header of messages: it tells
// a contact you have one even if the server says you don't.
export async function kemKeyHash(kemKey) {
  const hash = await sha256(concat(te.encode(`${KEM_KEY_HASH_CONTEXT}\n`), bytesOf(kemKey, KEM_KEY_BYTES, 'ML-KEM key')));
  return toBase64(hash.subarray(0, 16)).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

// ---------------------------------------------------------------- keys for yourself

// What only you read needs no public-key encryption: its keys come from `selfSecret`, one per
// purpose. They replace the "v1" ones, which come from your P-256 key pair.
export const SELF_KEY_PURPOSES = {
  notes: 'voicaw/notes-key/v2',
  dictionary: 'voicaw/dictionary-key/v2',
  emojiUsage: 'voicaw/emoji-usage-key/v2',
};

export async function deriveSelfKey(selfSecret, purpose) {
  if (!Object.values(SELF_KEY_PURPOSES).includes(purpose)) throw new Error('Unknown key purpose');
  return aesKeyFrom(bytesOf(selfSecret, SELF_SECRET_BYTES, 'self secret'), purpose);
}

// ---------------------------------------------------------------- hybrid key wrapping

// Binds a DM epoch's wrapped key to the two people, the epoch, who made it and whose copy it is.
// (Groups use groupCrypto.js groupKeyContext.)
export function dmEpochKeyContext(userA, userB, epoch, creatorId, memberId) {
  const [low, high] = [Number(userA), Number(userB)].sort((a, b) => a - b);
  return `${DM_EPOCH_KEY_CONTEXT}|${low}|${high}|${epoch}|${creatorId}|${memberId}`;
}

// The key that wraps: from the ML-KEM secret and the ECDH secret together, bound to the context
// and to everything both sides used. The ECDH half also proves who wrapped it, which ML-KEM
// alone doesn't: only the creator or the member can make that secret.
async function hybridWrappingKey({ kemSecret, myEncryptionPrivateKey, theirEncryptionKey, creatorEncryptionKey, memberEncryptionKey, memberKemKey, kemCiphertext, context }) {
  const theirs = await crypto.subtle.importKey('raw', bytesOf(theirEncryptionKey, P256_KEY_BYTES, 'encryption key'), ECDH, false, []);
  const ecdhSecret = new Uint8Array(await crypto.subtle.deriveBits({ name: 'ECDH', public: theirs }, myEncryptionPrivateKey, 256));
  // Every part has a fixed length, so they can't run into each other.
  const transcript = await sha256(concat(
    bytesOf(creatorEncryptionKey, P256_KEY_BYTES, 'encryption key'),
    bytesOf(memberEncryptionKey, P256_KEY_BYTES, 'encryption key'),
    memberKemKey,
    kemCiphertext
  ));
  return aesKeyFrom(concat(kemSecret, ecdhSecret), `${HYBRID_WRAP_CONTEXT}\n${context}\n${toBase64(transcript)}`);
}

// Wraps `keyBytes` (32 bytes) for one member, by whoever made it (the creator; it may be the same
// person, for their other devices). Public keys must be checked ones: your own from this device,
// theirs from contactKeys, never straight from the server.
// -> "v2." + base64(ML-KEM ciphertext || IV || AES-GCM(key)), always HYBRID_WRAP_LENGTH long
export async function wrapKeyHybrid(keyBytes, { myEncryptionPrivateKey, myEncryptionKey, memberEncryptionKey, memberKemKey, context }) {
  if (!(keyBytes instanceof Uint8Array) || keyBytes.length !== WRAPPED_KEY_BYTES) throw new Error('Invalid key to wrap');
  if (!context) throw new Error('Missing context');
  const kemKey = bytesOf(memberKemKey, KEM_KEY_BYTES, 'ML-KEM key');
  const { cipherText, sharedSecret } = ml_kem768.encapsulate(kemKey);
  const key = await hybridWrappingKey({
    kemSecret: sharedSecret,
    myEncryptionPrivateKey,
    theirEncryptionKey: memberEncryptionKey,
    creatorEncryptionKey: myEncryptionKey,
    memberEncryptionKey,
    memberKemKey: kemKey,
    kemCiphertext: cipherText,
    context,
  });
  const iv = crypto.getRandomValues(new Uint8Array(IV_BYTES));
  const wrapped = await crypto.subtle.encrypt({ name: 'AES-GCM', iv, additionalData: te.encode(context) }, key, keyBytes);
  return HYBRID_WRAP_PREFIX + toBase64(concat(cipherText, iv, new Uint8Array(wrapped)));
}

// A member opens their copy, with the creator's (checked) encryption key. -> the 32 bytes.
// Throws if anything differs from when it was wrapped: the keys, the creator or the context.
export async function unwrapKeyHybrid(envelope, { myEncryptionPrivateKey, myEncryptionKey, kemSeed, creatorEncryptionKey, context }) {
  if (typeof envelope !== 'string' || !envelope.startsWith(HYBRID_WRAP_PREFIX) || envelope.length !== HYBRID_WRAP_LENGTH) {
    throw new Error('Unsupported key envelope');
  }
  if (!context) throw new Error('Missing context');
  const bytes = bytesOf(envelope.slice(HYBRID_WRAP_PREFIX.length), HYBRID_WRAP_BYTES, 'key envelope');
  const kemCiphertext = bytes.subarray(0, KEM_CIPHERTEXT_BYTES);
  const { publicKey, secretKey } = ml_kem768.keygen(bytesOf(kemSeed, KEM_SEED_BYTES, 'ML-KEM seed'));
  // A wrong ciphertext gives a wrong secret rather than an error (FIPS 203); AES-GCM refuses it.
  const key = await hybridWrappingKey({
    kemSecret: ml_kem768.decapsulate(kemCiphertext, secretKey),
    myEncryptionPrivateKey,
    theirEncryptionKey: creatorEncryptionKey,
    creatorEncryptionKey,
    memberEncryptionKey: myEncryptionKey,
    memberKemKey: publicKey,
    kemCiphertext,
    context,
  });
  const iv = bytes.subarray(KEM_CIPHERTEXT_BYTES, KEM_CIPHERTEXT_BYTES + IV_BYTES);
  return new Uint8Array(await crypto.subtle.decrypt(
    { name: 'AES-GCM', iv, additionalData: te.encode(context) },
    key,
    bytes.subarray(KEM_CIPHERTEXT_BYTES + IV_BYTES)
  ));
}
