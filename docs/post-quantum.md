# Post-quantum encryption (design, not built yet)

Status: proposal, 2026-12-03. Nothing here is implemented. The decisions it needs from the user
are listed at the end (Open questions); once made they go in `docs/decisions.md` and this file
becomes the description of what was built.

## Why

A quantum computer big enough to run Shor's algorithm breaks every elliptic curve we use (P-256
ECDH and ECDSA, OPAQUE's ristretto255, Ed25519). Nobody can do that yet, but ciphertext recorded
today can be decrypted the day someone can ("harvest now, decrypt later"). Industry timelines
moved forward in 2026 (Cloudflare and Google both target full post-quantum security by 2029).

The symmetric parts (AES-256-GCM, HKDF-SHA-256, SHA-256/512, argon2id) are fine as they are.
Only the key agreement needs to change now; signatures can wait (see Not in this design).

## What's exposed today

Our server is untrusted for encrypted chats, so assume the attacker holds a copy of the database:
every public key and every envelope.

| What | Key comes from | Exposed? |
|---|---|---|
| DM messages, edits, reactions, link previews, DM call keys | `deriveConversationKey`: ECDH(my key, their key), fixed for the pair forever | **Yes, all history**: both public keys are in `users` |
| Attachments, voice messages | Random AES key inside the message (URL fragment) | Yes, through the message |
| Notes, spellcheck dictionary, emoji usage | ECDH of your own key pair (`deriveNotesKey` etc.) | **Yes**: computable from your public key alone |
| Group DM epoch keys (and so group messages and calls) | `wrapGroupKey`: ECDH(creator, member) | **Yes** |
| Key backup | AES-GCM under OPAQUE's `exportKey` | Not directly; see OPAQUE under Not in this design |
| Recovery backup | AES-GCM under HKDF(125-bit recovery code) | No |

The DM row is the worst: one break of one ECDH computation opens every message two people have
ever exchanged, and nothing about it changes over time.

## The plan in one paragraph

Give every user an **ML-KEM-768** key pair (FIPS 203) next to their P-256 keys, signed by their
identity key. Replace the fixed DM key with **DM key epochs**: whoever starts a conversation picks
a random seed, sends it to both people's ML-KEM keys, and both derive the conversation key from
the P-256 ECDH secret **and** that seed. This is a hybrid, so it's at least as strong as today
against today's attacks and only falls if both P-256 and ML-KEM are broken. Group epoch keys get
the same hybrid wrap. Notes, the dictionary and emoji usage stop using asymmetric crypto
altogether. Old messages stay readable (and stay exposed); everything new is protected.

This is the group DM epoch design (`docs/group-dms.md`) applied to two people, which keeps one
model for both kinds of chat.

## 1. The user's ML-KEM key

**Library.** `@noble/post-quantum` (pure JS; `ml_kem768`, checked 2026-12-03 at 0.7.1: public key
1184 bytes, secret key 2400, ciphertext 1088, shared secret 32; `keygen(seed)` takes a 64-byte
seed and is deterministic). WebCrypto's ML-KEM is still experimental in Chromium (Edge's origin
trial for it ended 2026-10-20) and other browsers don't have it. When `SubtleCrypto.supports('encapsulateBits', 'ML-KEM-768')`
is true everywhere we run, switch to it. The 64-byte seed is the same `raw-seed` format WebCrypto
imports, so keys carry over unchanged. Check the library's audit status before shipping.

**Where the seed comes from (recommended, see Open question 1).** Derived, not generated:

```
kemSeed = HKDF-SHA-256(ikm = PKCS#8 bytes of the identity private key,
                       salt = 32 zero bytes, info = "voicaw/kem-seed/v1", 64 bytes)
```

The identity private key is already in both backups, so every existing key backup **and every
recovery code already out there** yields the ML-KEM key with no format change. The cost: the
ML-KEM key can only be replaced by moving to `voicaw/kem-seed/v2` (or adding a counter), and it's
exactly as secret as the identity key, which it already is in practice. The PKCS#8 string in the
backup never changes (password changes re-wrap the same strings), so the derivation is stable.

**Published.** New columns (through `addColumn`): `users.kem_key` (base64 public key) and
`users.kem_key_signature`, an ECDSA signature by the identity key over
`voicaw/kem-key/v1\n<kemKey>`, checked by the server exactly like `encryption_key_signature`
(`routes/auth.js` `isValidEncryptionKeySignature`). Returned everywhere `encryption_key` is today
(`/dms-list`, inbox, group members, push `senderKeys`).

- **New accounts** send it with `/finaliseregister`.
- **Existing accounts** send it with a new `PUT /api/kem-key { kemKey, kemKeySignature }` the
  first time a device that has the PKCS#8 (a login, registration or recovery) runs the new app.
  The server checks the signature against the stored identity key and refuses a different key
  once one is set (only `v2` derivation could change it).
- **Own key check.** The backup doesn't contain the public ML-KEM key, but the device recomputes
  it from the seed and refuses to go on if the server publishes a different one (as
  `authService.js` does for the other public keys).

**Contacts.** `checkContactKeys` also verifies `kem_key_signature` against the pinned identity key
and returns `kemKey`; the pin stores it. Same identity key, so **no "key changed" warning and no
new safety numbers** for anyone. A contact without a `kem_key` yet (hasn't updated) gets `kemKey:
null`, and the conversation stays on the old format (section 5).

**On the device.** `keyStore` keeps the ML-KEM secret key. Unlike the P-256 keys it can't be a
non-extractable `CryptoKey` while we use a JS library, so a script injected into the page (XSS)
could copy it out, where today it can only use the keys through the open page. Mitigations: keep
it only in IndexedDB (never localStorage), and move to a non-extractable WebCrypto key the day
browsers support it. Worth stating in `docs/auth-and-encryption.md`'s known limits.

**Devices logged in before the update.** They hold only non-extractable P-256 keys, never the
PKCS#8, so they can't derive the seed. They keep working for old messages; for a conversation that
has moved to epochs they show a banner, "Type your password to keep reading new messages", which
runs the login's OPAQUE steps to open the backup (no new session) and stores the ML-KEM key. Tokens
last 30 days, so after a month every device has either done this or logged in again.

## 2. DM key epochs

**Table** `dm_key_epochs`: `user_low`, `user_high` (the two ids, ordered), `epoch` (1, 2, ...),
`creator_id`, `record` (the signed JSON below), `created_at`; unique `(user_low, user_high,
epoch)`. Deleting an account keeps its rows, like messages (the other person still needs them).

**Making an epoch** (the first message in a conversation, or a rotation):

1. Pick `seed`: 32 random bytes.
2. For each of the two people `m` (yourself included, so your other devices can open it):
   `(ct_m, ss_m) = ML-KEM.Encaps(kemKey_m)`, then
   `wrap_m = AES-GCM(HKDF(ss_m, "voicaw/dm-seed-wrap/v1|<low>|<high>|<epoch>|<m>"), seed)`.
   Your own `kemKey` comes from `keyStore`, theirs from the pin, never straight from the server.
3. The record, as the exact JSON that gets signed (fixed field order, like `makeRecord` for
   groups):
   `{"v":1,"low":…,"high":…,"epoch":…,"creator":…,"at":…,"keys":{"<low>":{"ct":…,"wrap":…},"<high>":{…}}}`
4. Sign it with your identity key (`voicaw/dm-key-record-sig/v1\n<record>`) and
   `POST /api/dm-keys { contactId, epoch, record, signature }`.

About 2.3 KB per epoch, once per conversation (not per message).

**Server.** Accepts only `epoch = latest + 1`, only from one of the two people, only between two
accounts that both have `kem_key`. A race loses with 409 and the loser uses the winner's (as group
epochs). `GET /api/dm-keys/:contactId` returns every epoch. The server can't read any of it; it can
withhold or serve different records to each side, which makes messages fail to open (a denial of
service it can already do by dropping messages).

**Opening.** Check the signature with the creator's *pinned* identity key, that the creator is one
of the two, that `low`/`high`/`epoch` match, then unwrap your `seed` and derive:

```
ecdh = ECDH(my P-256 key, their pinned P-256 key)   // as deriveConversationKey today
K    = HKDF-SHA-256(ikm = ecdh || seed,
                    salt = SHA-256(record),
                    info = "voicaw/dm-key/v2|<low>|<high>|<epoch>")  -> AES-256-GCM key
```

Including `ecdh` makes it a hybrid: if ML-KEM turns out to be weak, `K` is still as strong as the
current key. Salting with the record's hash binds `K` to exactly that record. Opened keys are kept
on the device as non-extractable `CryptoKey`s in a new `keyStore` store, keyed by contact and
epoch, cleared on logout; the service worker reads them from there for notifications.

**Rotation.** A new epoch when either person's P-256 or ML-KEM key changes, and optionally on a
schedule (Open question 3). This limits how much one leaked seed exposes. It isn't forward secrecy:
anyone who later gets a long-term ML-KEM secret key can still open old records. Real forward
secrecy needs per-device keys that get deleted, which is a separate, bigger project.

## 3. What uses the epoch key

- **DM messages and edits:** a new envelope `v3.<epoch>.<base64(IV || AES-GCM(header "\n" text))>`
  with `${dmContext(sender, recipient)}|v3|<epoch>` as additional data, so the server can't
  relabel the epoch. Headers (`messageHeaderText`) and `messageMisplaced` checks stay as they are.
  Edits keep the message's epoch. The server's length limits need the few extra characters
  (`getMaxEncryptedLength`).
- **Reactions:** the same epoch as their message, in a new fixed-length envelope. The server checks
  reaction lengths exactly (723 characters today), so it learns the new length too.
- **Link previews:** the message's epoch key, as now with the conversation key.
- **DM call keys:** the current epoch key, `callKeyContext` plus the epoch.
- **Attachments:** unchanged; their keys travel inside messages, which are now protected.

## 4. Notes, the dictionary and emoji usage

These are only ever read by you, so they don't need asymmetric crypto at all:

```
selfSecret = HKDF(PKCS#8 identity private key, "voicaw/self-secret/v1")
notesKey   = HKDF(ecdh_self || selfSecret, "voicaw/notes-key/v2")   // likewise dictionary-key/v2, emoji-usage-key/v2
```

Kept on the device as non-extractable keys, like the epoch keys. New notes use `v3.`-style
envelopes under the new key; the dictionary and emoji usage are single envelopes, so they're simply
saved under the new key at their next save (reading still accepts the old one). Old notes stay under
the old key (Open question 2).

## 5. Group DMs

`wrapGroupKey` gets a hybrid wrap: the creator encapsulates to the member's pinned `kemKey`, and the
wrapping key becomes `HKDF(ecdh || kem_ss, "voicaw/group-key-wrap/v2")`. The envelope is
`v2.<base64 ML-KEM ciphertext>.<the v1 envelope>`; `groupKeyContext` stays as it is. Adds 1088 bytes
per member per epoch (at most 10 members). Group messages, reactions and call keys use epoch keys,
so they're covered with no other change. Epochs only use the new wrap when every member has a
`kem_key`; otherwise the old one.

## 6. Notifications

The push payload adds `epoch`. The service worker looks up the cached epoch key; when it has none (a
conversation this device has never opened) and the epoch is new, the payload carries the
recipient's half of the record (about 1.9 KB in base64) if it still fits in web push's 4 KB, and the
service worker opens it with the stored ML-KEM key. Otherwise it shows "New message", as it already
does for messages too big to preview.

## 7. Rolling it out

1. Ship the ML-KEM key (section 1) on its own: generated, published, pinned, but unused. Nothing
   changes for anyone.
2. Ship reading `v3.` DMs, hybrid group wraps and the new self keys, in every app (web, desktop,
   Android), still writing the old formats.
3. Turn on writing behind an app-wide setting (`appSettings.js`, sent in `/api/config`) once enough
   people have updated (Open question 4). As with `v2.` DMs in November, apps from before step 2
   can't read new messages until they update.
4. Update `docs/auth-and-encryption.md`, `docs/group-dms.md`, `docs/decisions.md`, and the privacy
   policy if it lists stored public keys.

Tests: deterministic seed and own-key check; record verification (wrong creator, swapped
ciphertexts, wrong epoch, bad signature, unpinned key); the hybrid derivation against fixed test
vectors; server routes (race 409, signature check, refusing a second `kem_key`); `v3.` round trips
including reactions, edits and call keys; mixed old and new contacts; the push fallback; an e2e
script for a DM between an updated and a not-yet-updated account.

## Not in this design

- **History.** Messages sent before step 3 stay under the old fixed key and stay exposed to
  harvest-now-decrypt-later. The sooner step 3 ships, the less there is.
- **Signatures** (identity keys, the group membership log, message signatures, desktop update
  signatures). Forging needs a working quantum computer at the time, so recorded traffic doesn't
  help an attacker. Plan hybrid ML-DSA-65 alongside ECDSA before 2029. Identity keys feed safety
  numbers, so that change needs its own design for showing new numbers without alarming everyone.
- **OPAQUE.** ristretto255 is elliptic curve: with a quantum computer and the database, an attacker
  could guess passwords offline and open key backups (and so ML-KEM keys). There's no standard
  post-quantum OPAQUE yet. Meanwhile, strong passwords matter more, and recovery backups are safe.
- **TLS** to app.voicaw.com and api.voicaw.com: turn on `X25519MLKEM768` in nginx (OpenSSL 3.5 or
  newer). Host config, separate from this.
- **The web app's code**, which the server delivers, remains the gap it always was.

## Open questions

1. **ML-KEM seed:** derived from the identity key (recommended: no backup change, every existing
   recovery code keeps working) or generated and stored in the backups (can be replaced on its own,
   but every user would need a new recovery code, since the device can't re-wrap the recovery
   backup without the code)?
2. **Old messages and notes:** leave them under the old key (recommended for now), or build a
   re-encryption pass later? Re-encrypting DMs means the server accepting replaced content that
   isn't an edit.
3. **Scheduled rotation** of DM epochs (for example every 30 days), or only when keys change?
4. **When to turn on writing:** a fixed date after the desktop and Android releases, or once most
   active sessions are on the new version?
5. **Library:** `@noble/post-quantum` now, or wait for WebCrypto's ML-KEM (no date for Firefox or
   Safari)?
