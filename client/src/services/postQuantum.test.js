import { Buffer } from 'node:buffer';
import crypto_ from 'node:crypto';
import { beforeAll, describe, expect, it } from 'vitest';
import { ml_kem768 } from '@noble/post-quantum/ml-kem.js';
import { ml_dsa65 } from '@noble/post-quantum/ml-dsa.js';
import nist from '../test/nistVectors.json';
import vector from '../test/hybridWrapVector.json';
import {
  fromBase64, generateUserKeys, importEncryptionPrivateKey, importIdentityPrivateKey, toBase64,
  unwrapKeyBackup, unwrapRecoveryBackup, wrapKeyBackup, wrapRecoveryBackup, generateRecoveryCode, encryptMessage, decryptMessage,
} from './encryptionService';
import {
  deriveSelfKey, dmEpochKeyContext, generatePqSecrets, HYBRID_WRAP_LENGTH, KEM_CIPHERTEXT_BYTES, kemKeyHash, pqPublicKeys,
  pqSecretsIn, SELF_KEY_PURPOSES, signPqKeys, unwrapKeyHybrid, verifyPqKeys, wrapKeyHybrid,
} from './postQuantum';

const random = (n) => crypto.getRandomValues(new Uint8Array(n));

async function makePerson() {
  const keys = await generateUserKeys();
  const pq = generatePqSecrets();
  return {
    keys,
    pq,
    public: { ...keys.public, ...(await pqPublicKeys(pq)) },
    identityPrivate: await importIdentityPrivateKey(keys.private.identityKey),
    encryptionPrivate: await importEncryptionPrivateKey(keys.private.encryptionKey),
  };
}

let ann;
let bob;
let eve;
beforeAll(async () => {
  [ann, bob, eve] = await Promise.all([makePerson(), makePerson(), makePerson()]);
});

const wrapFor = (from, to, key, context) => wrapKeyHybrid(key, {
  myEncryptionPrivateKey: from.encryptionPrivate,
  myEncryptionKey: from.public.encryptionKey,
  memberEncryptionKey: to.public.encryptionKey,
  memberKemKey: to.public.kemKey,
  context,
});
const openAs = (me, from, envelope, context, other = {}) => unwrapKeyHybrid(envelope, {
  myEncryptionPrivateKey: me.encryptionPrivate,
  myEncryptionKey: me.public.encryptionKey,
  kemSeed: me.pq.kemSeed,
  creatorEncryptionKey: from.public.encryptionKey,
  context,
  ...other,
});

describe('the library against NIST vectors', () => {
  it('makes ML-KEM-768 keys', () => {
    for (const t of nist.kemKeygen) {
      const seed = new Uint8Array([...fromBase64(t.d), ...fromBase64(t.z)]);
      expect(toBase64(ml_kem768.keygen(seed).publicKey)).toBe(t.ek);
    }
  });

  it('encapsulates', () => {
    for (const t of nist.kemEncapsulate) {
      const { cipherText, sharedSecret } = ml_kem768.encapsulate(fromBase64(t.ek), fromBase64(t.m));
      expect([toBase64(cipherText), toBase64(sharedSecret)]).toEqual([t.c, t.k]);
    }
  });

  it('decapsulates, with the right secret for a changed ciphertext too', () => {
    expect(new Set(nist.kemDecapsulate.map((t) => t.reason)).size).toBe(2);
    for (const t of nist.kemDecapsulate) {
      expect(toBase64(ml_kem768.decapsulate(fromBase64(t.c), fromBase64(t.dk)))).toBe(t.k);
    }
  });

  it('refuses malformed public keys', () => {
    expect(nist.kemBadKeys.length).toBeGreaterThan(0);
    for (const t of nist.kemBadKeys) expect(() => ml_kem768.encapsulate(fromBase64(t.ek))).toThrow();
  });

  it('makes ML-DSA-65 keys', () => {
    for (const t of nist.dsaKeygen) expect(toBase64(ml_dsa65.keygen(fromBase64(t.seed)).publicKey)).toBe(t.pk);
  });
});

describe('account keys', () => {
  it('are random, and give the same public keys every time', async () => {
    expect(ann.pq.kemSeed).not.toBe(bob.pq.kemSeed);
    expect(await pqPublicKeys(ann.pq)).toEqual({ kemKey: ann.public.kemKey, sigKeyHash: ann.public.sigKeyHash });
  });

  it('are signed by the identity key', async () => {
    const pqKeysSignature = await signPqKeys(ann.public, ann.identityPrivate);
    const published = { ...ann.public, pqKeysSignature };
    expect(await verifyPqKeys(published)).toBe(true);
    expect(await verifyPqKeys({ ...published, kemKey: eve.public.kemKey })).toBe(false);
    expect(await verifyPqKeys({ ...published, sigKeyHash: eve.public.sigKeyHash })).toBe(false);
    expect(await verifyPqKeys({ ...published, identityKey: eve.public.identityKey })).toBe(false);
    expect(await verifyPqKeys({ ...published, pqKeysSignature: undefined })).toBe(false);
  });

  it('must be well formed even when signed', async () => {
    const short = { kemKey: toBase64(random(100)), sigKeyHash: ann.public.sigKeyHash };
    const pqKeysSignature = await signPqKeys(short, ann.identityPrivate);
    expect(await verifyPqKeys({ identityKey: ann.public.identityKey, ...short, pqKeysSignature })).toBe(false);
  });

  it('have a short hash for message headers', async () => {
    expect(await kemKeyHash(ann.public.kemKey)).toMatch(/^[A-Za-z0-9_-]{22}$/);
    expect(await kemKeyHash(ann.public.kemKey)).not.toBe(await kemKeyHash(bob.public.kemKey));
  });

  // Apps from before these keys open a backup and wrap `public` and `private` again as they are.
  it("survive today's backup code, within the server's size limit", async () => {
    const keys = { public: ann.keys.public, private: { ...ann.keys.private, pq: ann.pq } };
    const [oldExportKey, newExportKey] = [toBase64(random(64)), toBase64(random(64))];
    const opened = await unwrapKeyBackup(oldExportKey, await wrapKeyBackup(oldExportKey, keys));
    const backup = await wrapKeyBackup(newExportKey, opened);
    expect(pqSecretsIn(await unwrapKeyBackup(newExportKey, backup))).toEqual(ann.pq);
    expect(backup.length).toBeLessThan(4096); // server/routes/auth.js MAX_BACKUP_LENGTH

    const code = generateRecoveryCode();
    const recovery = await wrapRecoveryBackup(code, opened);
    expect(pqSecretsIn(await unwrapRecoveryBackup(code, recovery))).toEqual(ann.pq);
    expect(recovery.length).toBeLessThan(4096);
  });

  it('are null in a backup without them, and refused when damaged', () => {
    expect(pqSecretsIn(ann.keys)).toBe(null);
    const having = (pq) => ({ private: { pq } });
    expect(() => pqSecretsIn(having(null))).toThrow();
    expect(() => pqSecretsIn(having({ ...ann.pq, v: 2 }))).toThrow();
    for (const field of ['kemSeed', 'selfSecret', 'sigSeed']) {
      expect(() => pqSecretsIn(having({ ...ann.pq, [field]: undefined }))).toThrow();
      expect(() => pqSecretsIn(having({ ...ann.pq, [field]: toBase64(random(16)) }))).toThrow();
    }
  });
});

describe('keys for yourself', () => {
  it('are the same on each device, different for each purpose, and not extractable', async () => {
    const notes = await deriveSelfKey(ann.pq.selfSecret, SELF_KEY_PURPOSES.notes);
    const again = await deriveSelfKey(ann.pq.selfSecret, SELF_KEY_PURPOSES.notes);
    const dictionary = await deriveSelfKey(ann.pq.selfSecret, SELF_KEY_PURPOSES.dictionary);
    const envelope = await encryptMessage('hello', notes, 'test');
    expect(await decryptMessage(envelope, again, 'test')).toBe('hello');
    await expect(decryptMessage(envelope, dictionary, 'test')).rejects.toThrow();
    expect(notes.extractable).toBe(false);
  });

  it('refuse an unknown purpose', async () => {
    await expect(deriveSelfKey(ann.pq.selfSecret, 'voicaw/other')).rejects.toThrow();
    await expect(deriveSelfKey(ann.pq.selfSecret, undefined)).rejects.toThrow();
  });
});

describe('hybrid key wrapping', () => {
  const context = dmEpochKeyContext(1, 2, 1, 1, 2);

  it('gives the member the key, always at the same length', async () => {
    const key = random(32);
    const envelope = await wrapFor(ann, bob, key, context);
    expect(envelope.length).toBe(HYBRID_WRAP_LENGTH);
    expect(await openAs(bob, ann, envelope, context)).toEqual(key);
    expect(await wrapFor(ann, bob, key, context)).not.toBe(envelope);
  });

  it("wraps for your own other devices", async () => {
    const key = random(32);
    const own = dmEpochKeyContext(1, 2, 1, 1, 1);
    expect(await openAs(ann, ann, await wrapFor(ann, ann, key, own), own)).toEqual(key);
  });

  it('needs both halves: neither the P-256 key nor the ML-KEM seed is enough', async () => {
    const envelope = await wrapFor(ann, bob, random(32), context);
    await expect(openAs(bob, ann, envelope, context, { kemSeed: eve.pq.kemSeed })).rejects.toThrow();
    await expect(openAs(bob, ann, envelope, context, { myEncryptionPrivateKey: eve.encryptionPrivate })).rejects.toThrow();
  });

  it("doesn't open for the creator, anyone else, or as another creator's", async () => {
    const envelope = await wrapFor(ann, bob, random(32), context);
    await expect(openAs(ann, bob, envelope, context)).rejects.toThrow();
    await expect(openAs(eve, ann, envelope, context)).rejects.toThrow();
    // Eve, knowing every public key, can't make one that passes as Ann's.
    const forged = await wrapFor(eve, bob, random(32), context);
    await expect(openAs(bob, ann, forged, context)).rejects.toThrow();
  });

  it('is bound to its context', async () => {
    const envelope = await wrapFor(ann, bob, random(32), context);
    for (const other of [[1, 2, 2, 1, 2], [1, 3, 1, 1, 2], [1, 2, 1, 2, 2], [1, 2, 1, 1, 1]]) {
      await expect(openAs(bob, ann, envelope, dmEpochKeyContext(...other))).rejects.toThrow();
    }
    expect(dmEpochKeyContext(2, 1, 1, 1, 2)).toBe(context);
    expect(dmEpochKeyContext(10, 9, 1, 9, 10)).toBe(dmEpochKeyContext('9', '10', 1, 9, 10));
  });

  it('refuses an envelope changed in any part', async () => {
    const envelope = await wrapFor(ann, bob, random(32), context);
    const bytes = fromBase64(envelope.slice(3));
    for (const at of [0, KEM_CIPHERTEXT_BYTES - 1, KEM_CIPHERTEXT_BYTES, KEM_CIPHERTEXT_BYTES + 12, bytes.length - 1]) {
      const changed = bytes.slice();
      changed[at] ^= 1;
      await expect(openAs(bob, ann, `v2.${toBase64(changed)}`, context)).rejects.toThrow();
    }
    for (const bad of [`v1.${envelope.slice(3)}`, envelope.slice(0, -4), `${envelope}AAAA`, '', null]) {
      await expect(openAs(bob, ann, bad, context)).rejects.toThrow();
    }
  });

  it('refuses bad input rather than wrapping weakly', async () => {
    await expect(wrapFor(ann, bob, random(16), context)).rejects.toThrow();
    await expect(wrapFor(ann, bob, random(32), undefined)).rejects.toThrow();
    const without = { ...bob, public: { ...bob.public, kemKey: undefined } };
    await expect(wrapFor(ann, without, random(32), context)).rejects.toThrow();
    const malformed = { ...bob, public: { ...bob.public, kemKey: nist.kemBadKeys[0].ek } };
    await expect(wrapFor(ann, malformed, random(32), context)).rejects.toThrow();
  });
});

// The format written out again with Node's own crypto (OpenSSL's ML-KEM, not the library), so a
// mistake shared by wrap and unwrap shows, and a fixed envelope, so the format can't change
// without a test failing: envelopes made with it will be in the database.
describe('the format', () => {
  async function openWithNode(envelope, { memberPrivateKey, kemSeed, creatorKey, context }) {
    const b = (s) => Buffer.from(s, 'base64');
    const bytes = b(envelope.slice(3));
    const [ct, iv, sealed, tag] = [bytes.subarray(0, 1088), bytes.subarray(1088, 1100), bytes.subarray(1100, 1132), bytes.subarray(1132)];
    const { subtle } = crypto_.webcrypto;
    const alg = { name: 'ML-KEM-768' };
    const kem = await subtle.importKey('raw-seed', b(kemSeed), alg, true, ['decapsulateBits']);
    const kemSecret = Buffer.from(await subtle.decapsulateBits(alg, kem, ct));
    const kemKey = Buffer.from(await subtle.exportKey('raw-public', await subtle.getPublicKey(kem, ['encapsulateBits'])));
    const ecdh = crypto_.createECDH('prime256v1');
    ecdh.setPrivateKey(Buffer.from(crypto_.createPrivateKey({ key: b(memberPrivateKey), format: 'der', type: 'pkcs8' }).export({ format: 'jwk' }).d, 'base64url'));
    const transcript = crypto_.createHash('sha256').update(Buffer.concat([b(creatorKey), ecdh.getPublicKey(), kemKey, ct])).digest('base64');
    const key = crypto_.hkdfSync('sha256', Buffer.concat([kemSecret, ecdh.computeSecret(b(creatorKey))]), Buffer.alloc(32),
      `voicaw/hybrid-wrap/v1\n${context}\n${transcript}`, 32);
    const decipher = crypto_.createDecipheriv('aes-256-gcm', Buffer.from(key), iv).setAAD(Buffer.from(context)).setAuthTag(tag);
    return Buffer.concat([decipher.update(sealed), decipher.final()]).toString('base64');
  }

  it('is what an independent implementation reads', async () => {
    const key = random(32);
    const context = dmEpochKeyContext(1, 2, 7, 1, 2);
    const envelope = await wrapFor(ann, bob, key, context);
    expect(await openWithNode(envelope, {
      memberPrivateKey: bob.keys.private.encryptionKey, kemSeed: bob.pq.kemSeed, creatorKey: ann.public.encryptionKey, context,
    })).toBe(toBase64(key));
  });

  it("hasn't changed (src/test/hybridWrapVector.json)", async () => {
    const opened = await unwrapKeyHybrid(vector.envelope, {
      myEncryptionPrivateKey: await importEncryptionPrivateKey(vector.memberPrivateKey),
      myEncryptionKey: vector.memberKey,
      kemSeed: vector.kemSeed,
      creatorEncryptionKey: vector.creatorKey,
      context: vector.context,
    });
    expect(toBase64(opened)).toBe(vector.key);
    expect(await openWithNode(vector.envelope, vector)).toBe(vector.key);
    expect(vector.context).toBe(dmEpochKeyContext(1, 2, 1, 1, 2));
    expect(await kemKeyHash(vector.kemKey)).toBe(vector.kemKeyHash);
    const notes = await deriveSelfKey(vector.selfSecret, SELF_KEY_PURPOSES.notes);
    expect(await decryptMessage(vector.note, notes, 'voicaw/test')).toBe('hello');
  });
});
