# PARITY.md

What moves to Rust in Voicaw's installed app, and how far it has got, as of 2026-12-23 (branch
`rust-client`).

**The plan (chosen 2026-12-23):** one set of screens, in JavaScript, for the browser and the
installed app. In the installed app, Rust runs underneath them and does the work with keys,
encryption, storage and search. The browser stays JavaScript.

**Nothing is done yet.** Four modules are partly there: their logic is written in Rust (search, and
the post-quantum algorithms), but it runs as WebAssembly inside the page, not underneath the
installed app. No screen is in Rust; the one that was (Settings → Devices) is JavaScript again.

| | Done | Partial | Missing |
|---|---:|---:|---:|
| Modules | 0 | 4 | 35 |
| Functions and constants | 0 | 17 | 260 |
| Edge cases with a test | 0 | 25 | 228 |
| Edge cases from the code's comments | 0 | 4 | 227 |
| Calls and messages carrying ciphertext or keys | 0 | 0 | 54 |
| Stores to move | 0 | 0 | 5 |
| New pieces | 0 | 0 | 6 |
| **All rows** | **0** | **50** | **815** |

39 modules move, wholly or in part. 545 stay as they are, and 106 of those call
something that moves.

## How to read it

- **done**: it runs in Rust underneath the installed app. **partial**: the logic exists in Rust but
  only as WebAssembly in the page, or only some of it. **missing**: still only JavaScript.
- Source paths are relative to `client/src/`.
- **Verify**: `npx vitest run` in `client/` after `npm run build:core`; `node e2e/...` from the repo
  root with `node e2e/serve.mjs` going (`e2e/README.md`). *unit* means the module's own Vitest file.
  These check the JavaScript today. A step is done when the same edge cases pass in Rust and the
  same scripts pass in the real desktop app.
- Edge cases are the names of the tests, and the code's comments that state a condition, cut short.
  One nobody tested or wrote down isn't here, so read the source while porting.

## What it gives, and what it doesn't

- **Keys**: today they lie in the browser engine's own storage, which a program that can read your
  files could copy. Rust can lock them with the system's key storage, and the page would never hold
  them.
- **Not a complete shield**: the page still shows your messages, so bad code in the page could still
  read what it shows, or ask Rust to open more, while the app is running.
- **Memory doesn't drop.** The app is still Electron, and an empty Electron window is about 267 MB,
  some 70% of what the app uses idle (measured 2026-11-24, `docs/desktop-and-site.md`).
- **Everything that moves exists twice**, in Rust for the app and in JavaScript for the browser, and
  both must agree to the byte or people can't read each other's messages. That is the lasting cost.

## Order

Each step builds on the ones before it, and leaves an app that works. A module that uses something
from a later step keeps using the JavaScript version until then.

| Step | Modules | Lines |
|---|---:|---:|
| 1. Formats and cryptography | 7 | 1,887 |
| 2. Keys on this device | 4 | 408 |
| 3. Logging in | 3 | 438 |
| 4. Conversations | 13 | 3,478 |
| 5. Search and the offline copy | 5 | 900 |
| 6. Files | 5 | 734 |
| 7. The connection (last, and only if it earns it) | 2 | 766 |

Before step 1 comes what the React app never needed:

| New piece | Status | Verify |
|---|---|---|
| A native build of the Rust core, loaded by the desktop app, for Windows and Linux | missing | the installers start and `node e2e/desktop.mjs` passes |
| The door: a small set of `window.voicawDesktop` calls the page may make, each checked in the main process as the others are (`fromApp`) | missing | tests in `electron/test/` |
| One place in the client that picks Rust or JS, so the screens never ask which | missing | the client's whole test suite, run against both |
| Vectors both sides must pass: written once, read by Vitest and by `cargo test` | missing | as `client/src/test/nistVectors.json` is now |
| The key file, locked with the system's key storage; what happens on a Linux with none | missing | by hand on Windows, Linux with and without a keyring, a Steam Deck |
| Moving an existing install over (see What's stored) | missing | `node e2e/desktoplogin.mjs`, extended: old install, update, everything still there |

## Not part of it

- **The desktop shell** (`electron/`: window, tray, updates, overlay, game capture, sound capture)
  and **the login**, which the main process already keeps from the page.
- **Android**: Java words its notifications by loading the client's JavaScript, and reaching Rust
  from there is a job of its own. Decide after the desktop app has shown it's worth it.
- **Link cleaning**: in Rust already (`client/core/src/link_cleaner.rs`), as WebAssembly in every
  version. It touches no keys, so there's nothing to gain by moving it again.
- **Calls**: LiveKit runs in the page and needs the call's key there.

## What's stored, and moving an existing install

| Store | React source | When the app is updated | Status |
|---|---|---|---|
| `voicaw-keys` | `services/keyStore.js` | Can't be copied over: the browser won't give the keys out. Logging in once more brings them from the backup. | missing |
| `voicaw-contacts` | `services/contactKeys.js` | Must be copied over, with the verified marks. Lost, every contact would be trusted afresh and a swapped key would go unnoticed. | missing |
| `voicaw-groups` | `services/groupCache.js` | Copy the checked log and the newest name over, before anything logs out (that forgets them), so an older membership list or name is still refused. The groups' keys come again from the server, encrypted for you. | missing |
| `voicaw-search` | `services/searchIndex.js` | Made again from the history. | missing |
| `voicaw-offline` | `services/offlineCopy.js` | Made again as chats are opened. | missing |

Everything else kept on the device (theme, language, sizes, volumes...) stays in the page.

The earlier list, of every interaction and edge case in the whole React app, is still in the
branch's history: `git show 16853d1b:PARITY.md`. It assumed everything would be ported.

## Step 1: Formats and cryptography

Pure functions: bytes in, bytes out. Nothing in the app changes yet; the Rust results are held to the JavaScript ones with shared vectors.

### `services/encryptionService.js`

**missing** · 594 lines · Every message, reaction, backup and call-key format.

Verify: `npx vitest run src/services/encryptionService.test.js`; `node e2e/smoke.mjs`

| Function or constant | Status |
|---|---|
| `MESSAGE_PREFIX` | missing |
| `toBase64` | missing |
| `fromBase64` | missing |
| `generateUserKeys` | missing |
| `verifyEncryptionKey` | missing |
| `importIdentityPrivateKey` | missing |
| `importEncryptionPrivateKey` | missing |
| `wrapKeyBackup` | missing |
| `unwrapKeyBackup` | missing |
| `generateRecoveryCode` | missing |
| `normalizeRecoveryCode` | missing |
| `recoveryAuth` | missing |
| `recoveryVerifier` | missing |
| `wrapRecoveryBackup` | missing |
| `unwrapRecoveryBackup` | missing |
| `deriveConversationKey` | missing |
| `deriveNotesKey` | missing |
| `dmContext` | missing |
| `encryptMessage` | missing |
| `decryptMessage` | missing |
| `BOUND_MESSAGE_PREFIX` | missing |
| `MESSAGE_HEADER_BYTES` | missing |
| `MESSAGE_TIME_TOLERANCE_S` | missing |
| `messageHeaderText` | missing |
| `parseMessageHeader` | missing |
| `messageMisplaced` | missing |
| `markRepeatedMessages` | missing |
| `encryptDmMessage` | missing |
| `openDmMessage` | missing |
| `decryptDmText` | missing |
| `REACTION_PLAINTEXT_BYTES` | missing |
| `reactionContext` | missing |
| `encryptReaction` | missing |
| `decryptReaction` | missing |
| `generateCallKey` | missing |
| `callKeyContext` | missing |
| `encryptCallKey` | missing |
| `decryptCallKey` | missing |
| `deriveDictionaryKey` | missing |
| `dictionaryContext` | missing |
| `DICTIONARY_PAD_BYTES` | missing |
| `DICTIONARY_MAX_BYTES` | missing |
| `encryptDictionary` | missing |
| `decryptDictionary` | missing |
| `deriveEmojiUsageKey` | missing |
| `emojiUsageContext` | missing |
| `EMOJI_USAGE_BYTES` | missing |
| `encryptEmojiUsage` | missing |
| `decryptEmojiUsage` | missing |
| `decryptReactions` | missing |
| `decryptMessageRow` | missing |
| `decryptMessagesBatch` | missing |

| Behaviour or edge case | Status | From |
|---|---|---|
| user keys > generates an identity key that signs the encryption key | missing | unit |
| user keys > rejects an encryption key signed by someone else, or swapped in | missing | unit |
| key backup > round-trips the keys with the same exportKey | missing | unit |
| key backup > cannot be opened with another exportKey (wrong password) or if tampered with | missing | unit |
| key backup > accepts OPAQUE-style base64url export keys | missing | unit |
| direct messages > both people derive the same conversation key | missing | unit |
| direct messages > binds sender and recipient: a message cannot be passed off as from the other person | missing | unit |
| direct messages > a third party derives a different key and cannot decrypt | missing | unit |
| direct messages > notes: only your own key pair opens them, and their key is no DM key | missing | unit |
| direct messages > rejects unversioned or unknown formats | missing | unit |
| direct messages > decrypts pages including replies in either direction | missing | unit |
| message headers (v2 DMs) > carry a random id, the time, the reply and the edited message, inside the encryption | missing | unit |
| message headers (v2 DMs) > show when the server moves a message, points a reply elsewhere, or passes one off as an edit | missing | unit |
| message headers (v2 DMs) > mark the same message delivered twice | missing | unit |
| reactions > round-trips between the two people, always at the same length | missing | unit |
| reactions > can't be moved to another message or re-attributed | missing | unit |
| reactions > rejects empty or oversized reactions | missing | unit |
| reactions > are decrypted with their messages | missing | unit |
| call keys > reach the other person, and only for that call and those roles | missing | unit |
| call keys > are different every call | missing | unit |
| New keys for a new account. 'public' is published; 'private' only ever leaves the device inside the encrypted key backup. | missing | line 68 |
| True if 'encryptionKey' really was signed by 'identityKey'. | missing | line 90 |
| Encrypts the user's keys for storage on the server. | missing | line 148 |
| Throws if the backup can't be decrypted with this exportKey (wrong password / tampered). | missing | line 154 |
| A recovery code is 25 random Crockford base32 characters (125 bits), shown in groups of five. | missing | line 161 |
| The code in its canonical form (no dashes or spaces, upper case, O read as 0 and I/L as 1), or null if it can't be a recovery code. | missing | line 175 |
| Throws if the backup can't be decrypted with this code. | missing | line 208 |
| The key for your notes (a DM to yourself): ECDH between your own private and public encryption keys, so only your key pair can open them. | missing | line 221 |
| Both people in a DM share one key, so the sender and recipient are bound into every message (AES-GCM additional data): the server can't make a message look like it came from the other person, or move… | missing | line 242 |
| A message's text (DMs 'v2.', group messages 'v3.' in groupCrypto.js) starts with a header the sender writes, inside the encryption: one line of JSON '{ id, at, r, e }', then "\n" and the text. | missing | line 275 |
| How far a header's time may be from the server's, either way (clocks drift; an unsent message is encrypted again when it's retried). | missing | line 285 |
| Whether a message's header ('sent'; null for an older envelope, which has none) doesn't fit the row it came in: 'row' { id, parent\_message\_id, edited, timestamp, edited\_at }. | missing | line 310 |
| Marks rows (decrypted, with 'sent\_id' from their header) whose header id another row already has ('seen': ids from rows already shown, Map id -> row id): the same message delivered twice. | missing | line 321 |
| A DM's text and header: { text, sent } ('sent' null for a "v1." message, from before headers). | missing | line 348 |
| Every reaction is padded to this many bytes before encryption, so the server can't tell 👍 from 👨‍👩‍👧, a custom emoji, a poll vote or an answer added to a poll (the longest, about 480 bytes) by… | missing | line 370 |
| Binds a reaction to its message, the person reacting and the conversation, so the server can't move it to another message or make it look like the other person's. | missing | line 376 |
| A DM call's media key: 32 random bytes, made by the caller. | missing | line 417 |
| Your spellcheck dictionary (spellcheck/personalDictionary.js) is encrypted like notes: with a key your own key pair derives, under its own purpose, so it's never a notes or DM key. | missing | line 440 |
| Padded to steps of this many bytes, so its size only says roughly how many words it holds; the server takes envelopes up to a little over the largest (server/dictionary.js). | missing | line 450 |
| Always padded to exactly this many bytes, so the server can't tell how many emoji it holds (server/emojiUsage.js takes a little over its envelope). | missing | line 483 |
| Its poll's votes, bound to the poll (the parent), not this row. | missing | line 583 |

### `services/groupCrypto.js`

**missing** · 485 lines · The membership log, signatures, group keys and formats.

Needs: `services/encryptionService.js`

Screens and other JS that call it: `components/group/GroupMembers.jsx`, `components/group/NewGroupDialog.jsx`

Verify: `npx vitest run src/services/groupCrypto.test.js`; `node e2e/groups.mjs`, `node e2e/edithistory.mjs`

| Function or constant | Status |
|---|---|
| `SIGNED_PREFIX` | missing |
| `MESSAGE_PREFIX_V3` | missing |
| `SIGNATURE_BYTES` | missing |
| `MAX_GROUP_MEMBERS` | missing |
| `makeRecord` | missing |
| `signRecord` | missing |
| `verifyRecord` | missing |
| `entryHash` | missing |
| `GroupLogError` | missing |
| `verifyGroupLog` | missing |
| `generateGroupKey` | missing |
| `importGroupKey` | missing |
| `groupKeyContext` | missing |
| `wrapGroupKey` | missing |
| `unwrapGroupKey` | missing |
| `groupMessageContext` | missing |
| `groupReactionContext` | missing |
| `groupCallKeyContext` | missing |
| `messageSignatureContext` | missing |
| `reactionSignatureContext` | missing |
| `callKeySignatureContext` | missing |
| `encryptGroupMessage` | missing |
| `encryptGroupChatMessage` | missing |
| `decryptGroupMessage` | missing |
| `encryptGroupReaction` | missing |
| `decryptGroupReaction` | missing |
| `encryptGroupCallKey` | missing |
| `decryptGroupCallKey` | missing |
| `NAME_RECORD_BYTES` | missing |
| `MAX_GROUP_NAME` | missing |
| `groupNameContext` | missing |
| `cleanGroupName` | missing |
| `signGroupName` | missing |
| `sealGroupName` | missing |
| `openGroupName` | missing |
| `renamerIsMember` | missing |
| `groupPictureContext` | missing |
| `encryptGroupPicture` | missing |
| `decryptGroupPicture` | missing |

| Behaviour or edge case | Status | From |
|---|---|---|
| verifyGroupLog > replays a valid log | missing | unit |
| verifyGroupLog > rejects a change signed by someone else | missing | unit |
| verifyGroupLog > rejects a removal by anyone but the owner, and a member added by an outsider | missing | unit |
| verifyGroupLog > rejects dropped, reordered or edited entries | missing | unit |
| verifyGroupLog > never lets the owner come back after leaving | missing | unit |
| epoch keys > open only for that member, epoch and creator | missing | unit |
| signed messages > open with the sender's key, and only theirs | missing | unit |
| signed messages > catch a member posting as someone else | missing | unit |
| signed messages > catch a reply moved to another message, and an edit moved to another message | missing | unit |
| signed messages > put a header in v3 messages, signed with the rest, and still read v2 | missing | unit |
| signed messages > still read messages from before signing, as unsigned | missing | unit |
| signed messages > sign reactions too, at a fixed size | missing | unit |
| signed call keys > open only with the caller's signature, and only for that call | missing | unit |
| group names > signs the name by its renamer, seals it per epoch, and keeps the signature when sealed again | missing | unit |
| group names > gives every name the same size (as the server checks), and cleans it | missing | unit |
| group names > names the group picture in the signed record, which opens only with its key, group and id | missing | unit |
| Replays the log (entries [{ seq, record, signature }], in order) for group 'groupId', checking every rule, signature and hash. | missing | line 84 |
| What a message's signature covers besides its text: the group, epoch, sender, the message it replies to, and for an edit the message edited (so an edit can't be moved to another message, or a reply… | missing | line 221 |
| Signed text in a 'v2.' envelope, encrypted with the epoch key and signed with 'signingKey' (the sender's identity private key): link previews (and messages from before headers). | missing | line 265 |
| A group call's key (32 bytes), encrypted with the epoch key and signed by the caller, so a member working with the server can't start a call in someone else's name. | missing | line 315 |
| The name is a record the renamer signs with their identity key: JSON '{ v, group, version, renamer, name, initial, at, picture, change }' ('version' counts renames from 1; 'initial': set at creation,… | missing | line 335 |
| Opens an encrypted name and checks it: for this group, signed by its renamer ('identityKeyOf(userId)': their identity key from the group's checked log). -> { name, version, renamerId, initial, at,… | missing | line 401 |
| Whether a name record (openGroupName's) is from someone in the group now ('memberIds': a Set or array of ids). | missing | line 438 |
| A picture is encrypted with its own random key (32 bytes), bound to the group and the picture's id: "v1." + base64(IV \|\| AES-GCM(the image)). | missing | line 449 |
| The image's bytes, from the server's 'data' and the name record's 'picture'. | missing | line 473 |

### `services/chunkedAttachment.js`

**missing** · 209 lines · Files encrypted in pieces.

Screens and other JS that call it: `hooks/useAttachmentDrafts.js`, `services/shareService.js`, `services/voiceMessage.js`

Verify: `npx vitest run src/services/chunkedAttachment.test.js`; `node e2e/largeuploads.mjs`, `node e2e/video.mjs`

| Function or constant | Status |
|---|---|
| `CHUNK_SIZE` | missing |
| `TAG_BYTES` | missing |
| `toBase64Url` | missing |
| `fromBase64Url` | missing |
| `chunkCount` | missing |
| `encryptedSize` | missing |
| `importChunkKey` | missing |
| `chunkedEncryptor` | missing |
| `encryptChunkedAttachment` | missing |
| `decryptPoster` | missing |
| `encryptedRange` | missing |
| `decryptChunks` | missing |
| `decryptingStream` | missing |
| `decryptChunkedAttachment` | missing |

| Behaviour or edge case | Status | From |
|---|---|---|
| chunkedAttachment > sizes: one tag per 256 KiB, at least one chunk | missing | unit |
| chunkedAttachment > round-trips a file, and its poster | missing | unit |
| chunkedAttachment > decrypts any range from just the chunks that cover it | missing | unit |
| chunkedAttachment > refuses tampered, reordered or cut-short data | missing | unit |
| chunkedAttachment > encrypts a part at a time, the same as all at once | missing | unit |
| decryptingStream > decrypts a file arriving in pieces of any size | missing | unit |
| decryptingStream > decrypts an empty file | missing | unit |
| decryptingStream > refuses tampered, cut-short or overlong data | missing | unit |
| A fresh key and base nonce for encrypting 'file' (a File or Blob) a part at a time, so a big file is never in memory whole: { size, count, encrypt(first, last), poster(blob), key, nonce } ('key' and… | missing | line 65 |
| Encrypts 'file' (and its poster, a Blob, if any) with a fresh key, all at once (small files, sent in one request). | missing | line 106 |
| Decrypts the consecutive stored chunks 'first'.. that 'data' holds (as fetched for an encryptedRange). | missing | line 138 |
| Decrypts a whole stored file as it arrives: a TransformStream from its bytes (in pieces of any size, e.g. a fetch's body) to its plaintext, a chunk at a time, so saving a big file never holds it… | missing | line 166 |
| The whole file at once (downloads, and playing where there's no service worker). | missing | line 203 |

### `services/attachmentCrypto.js`

**missing** · 170 lines · Whole-file encryption and the attachment address. Reading an address (`parseAttachmentUrl`, `safeAttachmentType`, `inOwnStore`) is used by the screens and stays in JS as well.

Needs: `services/chunkedAttachment.js`

Screens and other JS that call it: `components/Attachment.jsx`, `components/MessageFiles.jsx`, `documents/editorSetup.js`, `hooks/useAttachmentDrafts.js`, `hooks/useAttachmentSrc.js`, `utils/attachmentMarkup.js`, `utils/imageGallery.js`

Verify: `npx vitest run src/services/attachmentCrypto.test.js`; `node e2e/uploads.mjs`

| Function or constant | Status |
|---|---|
| `ENCRYPTION_OVERHEAD_BYTES` | missing |
| `encryptAttachment` | missing |
| `decryptAttachment` | missing |
| `decryptThumbnail` | missing |
| `buildAttachmentUrl` | missing |
| `safeAttachmentType` | missing |
| `inOwnStore` | missing |
| `parseAttachmentUrl` | missing |

| Behaviour or edge case | Status | From |
|---|---|---|
| attachmentCrypto > round-trips a file through encrypt/decrypt with the key from the URL | missing | unit |
| attachmentCrypto > uses a different key and ciphertext for every upload of the same file | missing | unit |
| attachmentCrypto > fails to decrypt with the wrong key or tampered data | missing | unit |
| attachmentCrypto > produces URL-safe keys of a fixed length (the composer relies on it for length checks) | missing | unit |
| attachmentCrypto > returns null for URLs that are not encrypted attachments | missing | unit |
| attachmentCrypto > keeps only types that cannot hold script; the rest are plain files | missing | unit |
| attachmentCrypto > defaults a missing type and tolerates a missing size | missing | unit |
| attachmentCrypto > encrypts an image's thumbnail under the same key, but so neither passes for the other | missing | unit |
| attachmentCrypto > names an image's thumbnail in the fragment, only in the file's folder | missing | unit |
| attachmentCrypto > marks spoilers in the fragment, and only when asked | missing | unit |
| attachmentCrypto > carries media dimensions when both are known, and ignores bad ones | missing | unit |
| attachmentCrypto > builds and reads a streamable video (v2) with its nonce, duration and poster | missing | unit |
| attachmentCrypto > carries a PDF's number of pages (pg=), ignoring nonsense | missing | unit |
| attachmentCrypto > never lets a poster name point outside the file's folder | missing | unit |
| Encrypts 'file' (and its thumbnail, a Blob, if any) with a fresh key, as v1: no longer sent (attachmentUpload.js sends v2), kept for the tests of reading old files. | missing | line 46 |
| An attachment's type is whatever its sender wrote ('t='), and becomes the type of the decrypted blob: URL, which is the app's own origin. | missing | line 100 |
| Whether an address is in this server's file store ('s3Endpoint', from its config; false while that isn't known). | missing | line 116 |
| Only a plain name in the same folder: the URL can't point the poster anywhere else. | missing | line 154 |

### `services/linkPreviewCrypto.js`

**missing** · 149 lines · Sealed link previews.

Needs: `services/encryptionService.js`, `services/groupCrypto.js`

Verify: `npx vitest run src/services/linkPreviewCrypto.test.js`; `node e2e/previewprivacy.mjs`

| Function or constant | Status |
|---|---|
| `MAX_PREVIEWS_BYTES` | missing |
| `dmPreviewsContext` | missing |
| `groupPreviewsContext` | missing |
| `groupPreviewsSignatureContext` | missing |
| `checkedEmbed` | missing |
| `sealDmPreviews` | missing |
| `openDmPreviews` | missing |
| `sealGroupPreviews` | missing |
| `openGroupPreviews` | missing |

| Behaviour or edge case | Status | From |
|---|---|---|
| DM link previews > open for the message they were made for | missing | unit |
| DM link previews > don't open on another message, after an edit or with another key | missing | unit |
| DM link previews > only show previews for links in the text | missing | unit |
| DM link previews > keep as many as fit | missing | unit |
| checkedEmbed > keeps only what an embed may have | missing | unit |
| group link previews > open only when signed by the message's sender | missing | unit |
| Only the defined fields, so a checked embed has no 'undefined' in it. | missing | line 66 |
| The embeds in an opened payload, if it's for this message ('content', 'messageText'). | missing | line 96 |

### `services/safetyNumber.js`

**missing** · 47 lines · The number two people compare.

Needs: `services/encryptionService.js`

Screens and other JS that call it: `components/SafetyNumberDialog.jsx`

Verify: `npx vitest run src/services/safetyNumber.test.js`; `node e2e/safetynumbers.mjs`

| Function or constant | Status |
|---|---|
| `computeSafetyNumber` | missing |

| Behaviour or edge case | Status | From |
|---|---|---|
| safety numbers > are 60 digits in 12 groups, identical for both people | missing | unit |
| safety numbers > change if either key is swapped | missing | unit |

### `services/postQuantum.js`

**partial** · 233 lines · ML-KEM-768 and ML-DSA-65 are in Rust, as WebAssembly. The hybrid wrapping around them isn't. The app doesn't use this file yet.

Needs: `services/encryptionService.js`

Verify: `cargo test post_quantum` (in `client/core`); `npx vitest run src/services/postQuantum.test.js`

| Function or constant | Status |
|---|---|
| `KEM_SEED_BYTES` | missing |
| `KEM_KEY_BYTES` | missing |
| `KEM_CIPHERTEXT_BYTES` | missing |
| `HYBRID_WRAP_PREFIX` | missing |
| `HYBRID_WRAP_LENGTH` | missing |
| `generatePqSecrets` | missing |
| `pqSecretsIn` | missing |
| `pqPublicKeys` | partial |
| `signPqKeys` | partial |
| `verifyPqKeys` | partial |
| `kemKeyHash` | missing |
| `SELF_KEY_PURPOSES` | missing |
| `deriveSelfKey` | missing |
| `dmEpochKeyContext` | missing |
| `wrapKeyHybrid` | partial |
| `unwrapKeyHybrid` | partial |

| Behaviour or edge case | Status | From |
|---|---|---|
| the Rust core's ML-KEM and ML-DSA > make the keys NIST has | partial | unit |
| the Rust core's ML-KEM and ML-DSA > make a new secret every time, and refuse what is malformed | partial | unit |
| account keys > are random, and give the same public keys every time | partial | unit |
| account keys > are signed by the identity key | partial | unit |
| account keys > must be well formed even when signed | partial | unit |
| account keys > have a short hash for message headers | missing | unit |
| account keys > survive today's backup code, within the server's size limit | missing | unit |
| account keys > are null in a backup without them, and refused when damaged | missing | unit |
| keys for yourself > are the same on each device, different for each purpose, and not extractable | missing | unit |
| keys for yourself > refuse an unknown purpose | missing | unit |
| hybrid key wrapping > gives the member the key, always at the same length | partial | unit |
| hybrid key wrapping > wraps for your own other devices | partial | unit |
| hybrid key wrapping > needs both halves: neither the P-256 key nor the ML-KEM seed is enough | partial | unit |
| hybrid key wrapping > doesn't open for the creator, anyone else, or as another creator's | partial | unit |
| hybrid key wrapping > is bound to its context | partial | unit |
| hybrid key wrapping > refuses an envelope changed in any part | partial | unit |
| hybrid key wrapping > refuses bad input rather than wrapping weakly | partial | unit |
| the format > is what an independent implementation reads | partial | unit |
| the format > hasn't changed (src/test/hybridWrapVector.json) | partial | unit |
| An account's post-quantum secrets, base64: 'kemSeed' (its ML-KEM-768 key pair), 'selfSecret' (what only you read: deriveSelfKey) and 'sigSeed' (an ML-DSA-65 key pair, not used yet). | missing | line 78 |
| The secrets in an opened key backup, or null if the account has none yet. | missing | line 92 |
| What's published for them: { kemKey, sigKeyHash } (base64). | missing | line 104 |
| True if 'kemKey' and 'sigKeyHash' are well formed and 'identityKey' signed them. | missing | line 121 |
| A short hash of an ML-KEM key (22 characters), for the encrypted header of messages: it tells a contact you have one even if the server says you don't. | missing | line 133 |
| What only you read needs no public-key encryption: its keys come from 'selfSecret', one per purpose. | missing | line 142 |
| The key that wraps: from the ML-KEM secret and the ECDH secret together, bound to the context and to everything both sides used. | missing | line 164 |
| Every part has a fixed length, so they can't run into each other. | missing | line 170 |
| Wraps 'keyBytes' (32 bytes) for one member, by whoever made it (the creator; it may be the same person, for their other devices). | missing | line 180 |
| A member opens their copy, with the creator's (checked) encryption key. -> the 32 bytes. | missing | line 205 |

## Step 2: Keys on this device

Rust keeps the keys, in a file locked with the system's key storage, and never hands them to the page.

### `services/keyStore.js`

**missing** · 97 lines · Your private keys.

Needs: `services/encryptionService.js` (step 1)

Screens and other JS that call it: `components/SafetyNumberDialog.jsx`

Verify: `npx vitest run src/services/keyStore.test.js`; `node e2e/smoke.mjs`, `node e2e/desktoplogin.mjs`

| Function or constant | Status |
|---|---|
| `storeUserKeys` | missing |
| `loadEncryptionKey` | missing |
| `loadIdentityKey` | missing |
| `loadOwnPublicKeys` | missing |
| `clearUserKeys` | missing |

| Behaviour or edge case | Status | From |
|---|---|---|
| keyStore > has nothing before login | missing | unit |
| keyStore > stores non-extractable private keys that still work, plus own public keys | missing | unit |
| keyStore > clears everything on logout, including the old scheme's leftovers | missing | unit |
| ECDH private key for DMs, or null if this device isn't logged in. | missing | line 75 |

### `services/contactKeys.js`

**missing** · 103 lines · Contacts' keys pinned on first use, and which are verified.

Needs: `services/encryptionService.js` (step 1)

Screens and other JS that call it: `components/SafetyNumberDialog.jsx`

Verify: `npx vitest run src/services/contactKeys.test.js`; `node e2e/safetynumbers.mjs`

| Function or constant | Status |
|---|---|
| `getPinnedContact` | missing |
| `checkContactKeys` | missing |
| `acceptContactKeys` | missing |
| `setContactVerified` | missing |

| Behaviour or edge case | Status | From |
|---|---|---|
| contact keys (trust on first use) > trusts and remembers a contact the first time | missing | unit |
| contact keys (trust on first use) > blocks when the server later presents a different identity key | missing | unit |
| contact keys (trust on first use) > never uses keys whose signature does not check out | missing | unit |
| contact keys (trust on first use) > lets the user accept a changed key (unverified) | missing | unit |
| contact keys (trust on first use) > remembers verification | missing | unit |
| contact keys (trust on first use) > keeps separate trust per logged-in account on the same device | missing | unit |
| contact keys (trust on first use) > keeps separate trust per server | missing | unit |
| Checks the keys the server gave us for 'contact'. | missing | line 61 |
| The user accepts a contact's new identity key (after a 'changed' warning). | missing | line 90 |
| After comparing safety numbers (or to undo that). | missing | line 97 |

### `services/groupCache.js`

**missing** · 96 lines · What this device checked about each group.

Verify: `npx vitest run src/services/groupCache.test.js`; `node e2e/groupnames.mjs`

| Function or constant | Status |
|---|---|
| `recallGroup` | missing |
| `rememberGroup` | missing |
| `rememberGroupName` | missing |
| `forgetGroup` | missing |
| `forgetGroups` | missing |

| Behaviour or edge case | Status | From |
|---|---|---|
| groupCache > keeps epoch keys usable, adds new ones, and keeps the newer name | missing | unit |
| groupCache > is only another account's after logging in as it, and goes when forgotten | missing | unit |
| Saves what openGroup checked: 'keys' (Map epoch -> CryptoKey), 'identityKeys' (Map), 'members' (kept from before if not given), 'name' (or null when it couldn't be read), 'log' ({ length, hash },… | missing | line 50 |
| After a name was read without opening the group (the conversation list). | missing | line 73 |
| (A name saved before pictures existed is saved again, picture included.) | missing | line 77 |

### `services/logout.js`

**missing** · 112 lines · Forgetting the keys and copies.

Needs: `services/offlineCopy.js` (step 5), `utils/api.js` (step 7), `utils/ws-client.js` (step 7), `services/keyStore.js`, `services/groupCache.js`, `voice/callClient.js` (step 4), `services/searchIndex.js` (step 5)

Screens and other JS that call it: `App.jsx`, `AuthProvider.jsx`, `components/ServerChoice.jsx`

Verify: `npx vitest run src/services/logout.test.js`; `node e2e/logoutoffline.mjs`, `node e2e/devices.mjs`

| Edge case (only those about keys) | Status | From |
|---|---|---|
| logOut > ends the session on the server, then forgets the login | missing | unit |
| logOut > forgets the login when the server refuses connections | missing | unit |
| forgetLogin > asks the server nothing | missing | unit |
| forgetLogin > tells the Android app to drop pushes from now on | missing | unit |
| forgetLogin > forgets everything stored for the account, but keeps this device's settings | missing | unit |
| forgetLogin > clears the rest when one part fails | missing | unit |
| Before the token goes: the server must forget this device, or it would keep receiving this account's notifications after logout. | missing | line 35 |
| localStorage keys that are about the account rather than this device: which channel each guild was last on, the chat the app reopens on and the DM page, collapsed categories and tasks, the old emoji… | missing | line 56 |
| Everything this device keeps for the logged-in account, forgotten without asking the server: the login, keys, group keys, the search and offline copies, drafts and the account's own localStorage… | missing | line 74 |
| One logout at a time: ending the session also tells this device's own socket ('session\_revoked', which logs out too), and a second logout running late, after logging in again, would end and forget… | missing | line 98 |

## Step 3: Logging in

The password opens the key backup, so from here on the page never sees the keys at all.

### `services/opaqueSession.js`

**missing** · 58 lines · The password exchange (OPAQUE).

Verify: `npx vitest run src/services/opaqueSession.test.js`; `node e2e/smoke.mjs`, `node e2e/recovery.mjs`

| Function or constant | Status |
|---|---|
| `withOpaque` | missing |

| Behaviour or edge case | Status | From |
|---|---|---|
| withOpaque > runs the exchange in a module worker of its own, ended once it has finished | missing | unit |
| withOpaque > passes the worker's errors on and still ends it when the exchange fails | missing | unit |
| withOpaque > runs OPAQUE in the page where there are no workers | missing | unit |

### `services/authService.js`

**missing** · 360 lines · Logging in, signing up, changing the password, recovery, two-factor. The forms stay.

Needs: `utils/api.js` (step 7), `services/encryptionService.js` (step 1), `services/keyStore.js` (step 2), `services/groupKeys.js` (step 4), `services/opaqueSession.js`

Screens and other JS that call it: `components/AccountSecuritySettings.jsx`, `components/DeleteAccountSettings.jsx`, `components/Login.jsx`, `components/PendingApproval.jsx`, `components/TwoFactorAlert.jsx`, `components/TwoFactorSettings.jsx`

Verify: no test of its own; through `src/components/AccountSecuritySettings.test.jsx`, `src/components/DeleteAccountSettings.test.jsx`; `node e2e/recovery.mjs`, `node e2e/twofactor.mjs`, `node e2e/smoke.mjs`

| Function or constant | Status |
|---|---|
| `MIN_PASSWORD_LENGTH` | missing |
| `suspendedText` | missing |
| `logIn` | missing |
| `register` | missing |
| `inviteCode` | missing |
| `changePassword` | missing |
| `saveRecoveryCode` | missing |
| `createRecoveryCode` | missing |
| `fetchTwoFactor` | missing |
| `dismissTwoFactorFailures` | missing |
| `newTwoFactorSecret` | missing |
| `enableTwoFactor` | missing |
| `disableTwoFactor` | missing |
| `newBackupCodes` | missing |
| `fetchOwnedGuilds` | missing |
| `deleteAccount` | missing |
| `startRecovery` | missing |

| Behaviour or edge case | Status | From |
|---|---|---|
| The password is what the encryption keys are protected with, so insist on a reasonable length. | missing | line 21 |
| Sends and resolves to the response body; a refusal throws the server's own message (e.g. "Username already exists", or too many attempts), with its 'code' if it has one. | missing | line 32 |
| A request that logs in (or signs up, or recovers an account): sent as logged out, whatever is saved. | missing | line 45 |
| OPAQUE runs in a worker of its own for each exchange (opaqueSession.js), loaded only when logging in, signing up or checking a password. | missing | line 51 |
| Resolves to the user ({ id, username, ... }); throws an Error with a message to show. | missing | line 54 |
| clientLoginState is this device's secret half of the OPAQUE exchange: never send it. perAttempt: the server keeps this login under its own 'loginId', so someone else starting logins for the same name… | missing | line 64 |
| The exportKey stays in this closure (never sent, never stored) until a code is given. | missing | line 81 |
| The keys are encrypted with OPAQUE's exportKey, which only this password produces. | missing | line 95 |
| The server must publish exactly the public keys in our own backup; otherwise other people would be encrypting to keys that aren't ours. | missing | line 102 |
| A new password's registration record and the keys encrypted for it. | missing | line 137 |
| Creates the account with new keys and a recovery code, with app invite 'invite' (optional, see server/signups.js). | missing | line 154 |
| perAttempt: the server keeps this login under its own 'loginId', so someone else starting logins for the same name meanwhile can't break it. | missing | line 206 |
| Logged in: stores 'code' as the account's recovery code (any old one stops working). | missing | line 231 |
| A new authenticator secret for setting it up: 20 random bytes in base32 (what the apps take), and the otpauth:// link its QR code holds. | missing | line 256 |
| Turns two-factor on with 'secret' (newTwoFactorSecret) once the app's 'code' matches it. | missing | line 276 |
| New backup codes (the old ones stop working). | missing | line 288 |
| Your guilds that stop the account being deleted until they're handed over or deleted. | missing | line 294 |
| Logged in: deletes the account (see server/accounts.js). | missing | line 299 |
| An account still waiting for approval can't be in any (or ask for them). | missing | line 306 |
| A group changed meanwhile: sign again. | missing | line 312 |
| A new code, not stored yet (see saveRecoveryCode): after logging in to an account that has none, it's shown first and only saved once the user says they've kept it. | missing | line 319 |
| Logged out, password forgotten, step 1: checks the recovery code and opens the keys with it, changing nothing. | missing | line 323 |

### `services/opaqueWorker.js`

**missing** · 20 lines · Its worker, no longer needed in the installed app.

Verify: `node e2e/smoke.mjs`

## Step 4: Conversations

The chats ask Rust to open and seal messages by conversation, instead of holding a key. Only the key handling moves out of these modules; lists, paging and drawing stay.

### `services/groupKeys.js`

**missing** · 420 lines · Opening a group: checking its log, its people's keys and its epochs.

Needs: `services/encryptionService.js` (step 1), `services/keyStore.js` (step 2), `services/contactKeys.js` (step 2), `services/groupCrypto.js` (step 1), `services/groupCache.js` (step 2)

Screens and other JS that call it: `components/group/GroupDm.jsx`, `components/group/GroupMembers.jsx`, `components/group/NewGroupDialog.jsx`

Verify: `npx vitest run src/services/groupKeys.test.js`; `node e2e/groups.mjs`

| Function or constant | Status |
|---|---|
| `GroupKeyProblem` | missing |
| `openGroup` | missing |
| `epochStillPrivate` | missing |
| `currentEpoch` | missing |
| `createGroup` | missing |
| `changeMembership` | missing |
| `renameGroup` | missing |
| `setGroupPicture` | missing |
| `groupProfileOf` | missing |
| `leaveEntry` | missing |
| `acceptChangedKeys` | missing |

| Behaviour or edge case | Status | From |
|---|---|---|
| openGroup: a log cut short > refuses a log shorter than one this device has seen (a removal hidden) | missing | unit |
| openGroup: a log cut short > refuses a different log, and takes one that carries on from the one seen | missing | unit |
| openGroup: a log cut short > takes the same log again after the first one, and a longer one after a retry | missing | unit |
| currentEpoch: the epoch to send with > goes by what's bound into each key, not the server's latest\_epoch | missing | unit |
| currentEpoch: the epoch to send with > makes a new epoch for the members there are when there's none since the last change | missing | unit |
| epochStillPrivate > is false once anyone the key was made for has left, and not changed by additions | missing | unit |
| group names > never shows a plaintext name from the server | missing | unit |
| group names > keeps the signed name it has seen when the server leaves it out | missing | unit |
| group names > doesn't show a name signed by someone who has left, sealed under an epoch they still have | missing | unit |
| Whether 'log' (checked) goes on from the one this device saw last ('saved': groupCache's { length, hash }): no shorter, and the same entries up to there. | missing | line 50 |
| The group's log, checked, and going on from the one this device saw last. | missing | line 58 |
| Only current members matter here: former ones' keys are only used to open epochs they made, which encryptionKeyOf checks against the log. | missing | line 79 |
| Someone's current encryption key, only if the identity key the log gives them signed it. | missing | line 96 |
| The epoch made for the group as it is now (after the log's last entry, by someone still in it), from the keys this device opened, or null. | missing | line 135 |
| Whether epoch 'epoch''s key is still only the members': everyone it was made for (the members after its log entry) is in the group now. | missing | line 146 |
| The group's name, checked: { name ('' for none), version, renamerId, initial, signed } (the newest this device has seen: an older one from the server is ignored); null if it can't be read. | missing | line 155 |
| What a new epoch carries: the current name for the server's version of it, or null for a group whose name isn't encrypted yet. | missing | line 183 |
| Every current member's copy of a fresh epoch key (by me), for the membership after log entry 'logSeq', carrying the group's 'name' (nameToCarry's). -> { body (for the server), key (CryptoKey) } | missing | line 191 |
| The epoch to send with now: { epoch, key, group } (group: the openGroup result it came from). | missing | line 219 |
| (The server's latest is only a hint for the number: it refuses a wrong one.) | missing | line 227 |
| Someone else made it first, or the members changed again: look again. | missing | line 240 |
| A contact's row with keys this device trusts (pinned, as for a DM). | missing | line 252 |
| The first name ('' for none) is version 1, not shown as a rename. | missing | line 282 |
| Adds 'user' (a row with public keys), removes them (the owner), or leaves ('type: 'leave'', no user). | missing | line 289 |
| A new version of the group's name record (any member), signed by me and encrypted with the current epoch (made first if the members changed, so nobody who's left reads it): 'change' is { name } (a… | missing | line 330 |
| Encrypted once: a retry names the same picture. | missing | line 337 |
| A name that isn't trusted (readName) isn't carried over under my signature: a rename drops its picture, a new picture its name. | missing | line 343 |
| Sets the group's picture ('bytes': the image, already cropped and shrunk) or removes it (null). | missing | line 374 |
| A group's name and picture for the conversation list, from its summary (GET /group-dms): { name ('' when it has none), picture ({ id, key } or null) }, or null when they can't be read. | missing | line 379 |
| No encrypted name (or the server left it out): the newest one this device has seen, if any, never a plaintext one from the server. | missing | line 385 |
| Names saved before pictures existed don't say whether there's one. | missing | line 388 |
| Renamed by someone this device hasn't seen in the group yet, say: open it. | missing | line 401 |
| (Also when the renamer isn't among the members saved here: openGroup checks the current log.) | missing | line 404 |
| After a "key changed" warning: trust their new key (like accepting it in a DM). | missing | line 416 |

### `voice/callClient.js`

**missing** · 536 lines · Opening and sealing a call's key. The call's own key still goes to LiveKit in the page.

Needs: `utils/ws-client.js` (step 7), `services/encryptionService.js` (step 1), `services/keyStore.js` (step 2), `services/contactKeys.js` (step 2), `services/groupCrypto.js` (step 1), `services/groupKeys.js`

Screens and other JS that call it: `components/DmMenu.jsx`, `components/Layout.jsx`, `components/call/CallPanel.jsx`, `components/call/IncomingCall.jsx`, `components/group/GroupCallPanel.jsx`, `components/group/GroupDm.jsx`, `components/voice/VoiceBar.jsx`, `hooks/useAndroidApp.js`, `hooks/useCall.js`, `hooks/useDesktopApp.js`, `hooks/useNotificationCallActions.js`

Verify: `npx vitest run src/voice/callClient.test.js`; `node e2e/calls.mjs`, `node e2e/groups.mjs`

| Edge case (only those about keys) | Status | From |
|---|---|---|
| callClient > sends an encrypted key that the person called opens to the same key | missing | unit |
| callClient > won't call someone whose key changed | missing | unit |
| catching up with the server > leaves a call the server forgot while still in its room (an API restart) | missing | unit |
| group calls > joins with the key the caller signed, made for the members there are now | missing | unit |
| group calls > still joins after someone was added (they never had the key) | missing | unit |
| group calls > won't join a call whose key someone who has left the group holds | missing | unit |
| group calls > hangs up and says why when someone sends audio or video that isn't encrypted | missing | unit |
| 1:1 calls this device has answered (their ids, the newest last), kept across reloads: a call's key is bound to its id (callKeyContext), and nothing else makes an id single-use, so a server ringing… | missing | line 68 |
| The DM conversation key with 'peer' (a user row with their public keys), from the key this device has pinned for them (checked like opening the chat does). | missing | line 131 |
| Why a call failed: this device's own reasons (a changed key) are already in words; the fallback ('calls.errors.\*') only stands in for a refusal the server gave no reason for. | missing | line 149 |
| The server doesn't have it. Over, unless it's a call whose room we're still in (an API restart forgets calls, and people keep talking) or one still being placed (ringing, not in its room yet). | missing | line 233 |
| Leaves call 'id' (if it's still this device's) and says why ('reason', a translation key): something about it can't be trusted. | missing | line 342 |
| Someone left the group (or was removed) during its call: they still have the call's key, so the call isn't private any more and this device leaves it (the next call has a new key). | missing | line 350 |
| Only from someone in the group now, with a key nobody who has left holds (the server could otherwise bring back an old call, or one a removed member made). | missing | line 402 |

### `services/groupPictures.js`

**missing** · 22 lines · Decrypting a group's picture.

Needs: `services/groupCrypto.js` (step 1)

Screens and other JS that call it: `hooks/useGroupPicture.js`

Verify: no test of its own; through `src/components/group/GroupMembers.test.jsx`; `node e2e/grouppictures.mjs`

### `emoji/emojiUsage.js`

**missing** · 234 lines · Your emoji usage, encrypted for yourself.

Needs: `utils/api.js` (step 7), `utils/ws-client.js` (step 7), `services/encryptionService.js` (step 1), `services/keyStore.js` (step 2)

Screens and other JS that call it: `components/EmojiPicker.jsx`, `components/EmojiSuggestions.jsx`, `emoji/emojiAutocomplete.js`, `emoji/quickReactions.js`, `hooks/useEmojiUsageSync.js`

Verify: `npx vitest run src/emoji/emojiUsage.test.js`; `node e2e/emojiusage.mjs`

| Edge case (only those about keys) | Status | From |
|---|---|---|
| emoji usage > loads the account's, counts uses and saves them encrypted, a burst at once | missing | unit |
| emoji usage > counts reactions apart, saved encrypted and kept across another save | missing | unit |
| emoji usage > is the account's, not the device's: forgotten on logging out | missing | unit |
| Loads it for 'userId' and keeps it current (the 'emoji\_usage' event, and again after a reconnect); -> a function that stops and forgets it (logging out). | missing | line 182 |

### `spellcheck/personalDictionary.js`

**missing** · 149 lines · Your dictionary, encrypted for yourself.

Needs: `utils/api.js` (step 7), `utils/ws-client.js` (step 7), `services/encryptionService.js` (step 1), `services/keyStore.js` (step 2)

Screens and other JS that call it: `components/PageMenus.jsx`, `components/SpellcheckSettings.jsx`, `hooks/useDictionarySync.js`, `spellcheck/checker.js`, `utils/editActions.js`

Verify: `npx vitest run src/spellcheck/personalDictionary.test.js`; `node e2e/textmenu.mjs`

| Edge case (only those about keys) | Status | From |
|---|---|---|
| the personal dictionary > loads, adds and removes words (any case), saving them encrypted | missing | unit |
| the personal dictionary > takes your other devices' changes, and forgets it all on logging out | missing | unit |
| Loads it for 'userId' and keeps it current (the 'dictionary' event, and again after a reconnect); -> a function that stops and forgets it (logging out). | missing | line 115 |

### `services/groupSend.js`

**missing** · 30 lines · Encrypting and signing.

Needs: `services/keyStore.js` (step 2), `services/groupCrypto.js` (step 1), `services/groupKeys.js`

Verify: no test of its own; through `src/services/chatSend.test.js`; `node e2e/groups.mjs`, `node e2e/share.mjs`

### `services/chatSend.js`

**missing** · 84 lines · Encrypting for a chat that isn't open.

Needs: `services/encryptionService.js` (step 1), `services/keyStore.js` (step 2), `services/contactKeys.js` (step 2), `services/groupSend.js`, `services/linkPreviewCrypto.js` (step 1)

Screens and other JS that call it: `components/ShareDialog.jsx`

Verify: `npx vitest run src/services/chatSend.test.js`; `node e2e/share.mjs`

| Edge case (only those about keys) | Status | From |
|---|---|---|
| sendToChat (the share screen) > encrypts a DM with the key the device trusts, never the server's as it is | missing | unit |
| sendToChat (the share screen) > refuses a DM whose keys changed | missing | unit |
| sendToChat (the share screen) > sends your notes to yourself, with the notes key | missing | unit |
| Their keys changed (or are broken): only their chat can show that and let you accept them. | missing | line 47 |

### `hooks/useGroupList.js`

**missing** · 130 lines · Group names in the list.

Needs: `utils/ws-client.js` (step 7), `services/groupCache.js` (step 2), `services/groupKeys.js`

Screens and other JS that call it: `components/Layout.jsx`

Verify: `npx vitest run src/hooks/useGroupList.test.js`; `node e2e/groupnames.mjs`

| Edge case (only those about keys) | Status | From |
|---|---|---|
| The name version each group's shown 'name' is from, so a slower decryption of an older one doesn't replace a newer one. | missing | line 27 |
| A summary from the server, without any plaintext 'name' (anyone could have written it; the decrypted one, already shown, stays until the new one is read). | missing | line 46 |

### `services/pushNotifications.js`

**missing** · 351 lines · Reading a message for its notification.

Needs: `services/encryptionService.js` (step 1), `services/keyStore.js` (step 2), `services/contactKeys.js` (step 2), `services/groupCrypto.js` (step 1), `services/groupCache.js` (step 2)

Screens and other JS that call it: `android/notifyPage.js`, `hooks/useDesktopApp.js`, `hooks/useInbox.js`, `service-worker.js`

Verify: `npx vitest run src/services/pushNotifications.test.js`; `node e2e/reactions.mjs`, `node e2e/previewprivacy.mjs`

| Edge case (only those about keys) | Status | From |
|---|---|---|
| notificationFromPush > decrypts the preview with the sender key this device remembered, one notification per chat | missing | unit |
| notificationFromPush > summarises attachments instead of showing their URLs and keys | missing | unit |
| notificationFromPush > shows no preview for a sender whose key this device has not checked yet | missing | unit |
| with the sender's keys in the push > checks them as opening the chat would, then shows the text | missing | unit |
| with the sender's keys in the push > falls back to the remembered key when they do not check out (changed identity, bad signature) | missing | unit |
| with the sender's keys in the push > a key that is not the real sender's gets nothing | missing | unit |
| with the sender's keys in the push > never remembers keys for an account other than the one logged in here | missing | unit |
| with the sender's keys in the push > fails closed if the server swapped sender and recipient | missing | unit |
| with the sender's keys in the push > falls back when previews are off, the device is logged out, or there is no ciphertext | missing | unit |
| with the sender's keys in the push > leaves guild messages' and bot DMs' text out when previews are off | missing | unit |
| with the sender's keys in the push > shows non-DM pushes (e.g. the test notification) as sent | missing | unit |
| group notifications > decrypts the group's name and the message with the keys saved on the device | missing | unit |
| group notifications > doesn't show a message whose signature isn't its sender's, nor one when previews are off | missing | unit |
| reaction notifications > opens a DM reaction with the key this device checked, and the message for a preview | missing | unit |
| reaction notifications > shows nothing for a reaction it can't open: unchecked key, swapped people, another message | missing | unit |
| in groups > opens a signed reaction with the group's saved keys | missing | unit |
| in groups > shows nothing for a vote, a reaction not signed by its reactor, someone else's message or an unknown group | missing | unit |
| "pinned a message" and "poll ended" notifications > words a DM pin with the pinned message's text, opened with the checked key | missing | unit |
| "pinned a message" and "poll ended" notifications > opens a group one with the saved keys, only if signed by its sender | missing | unit |
| The sender's encryption key for a DM push to decrypt with, or null. | missing | line 29 |
| A remembered key that isn't the sender's current one just fails to decrypt (fails closed). | missing | line 50 |
| DM pushes carry the end-to-end encrypted message when it fits in a push. | missing | line 54 |
| Group pushes (messages and calls) carry the group's encrypted name, and messages the signed, encrypted message when it fits. | missing | line 83 |
| A reaction to your message in a DM: opened with the reactor's key this device has already checked and remembered (never a key from the push), bound to the message, its two people and the reactor, so… | missing | line 136 |
| The same in a group: the group keys saved on this device (groupCache.js), and the reaction only if its signature is the reactor's. -> { title, body } or null. | missing | line 159 |
| Someone reacted to your message (server/reactionPushes.js). | missing | line 189 |
| The plaintext of the message a "pinned" or "poll ended" push is about ('messageCiphertext'), opened like a preview: in a DM with the other person's key this device checked (never a key from the push)… | missing | line 207 |
| Pushes whose body is a message's text, which Settings → Privacy's "Show message text in notifications" (settingsStore 'notificationPreviews') leaves out. | missing | line 262 |

### `hooks/useConversation.js`

**missing** · 557 lines · DMs and notes: opening rows, sending, editing, reactions, previews.

Needs: `services/offlineCopy.js` (step 5), `utils/ws-client.js` (step 7), `services/encryptionService.js` (step 1), `services/keyStore.js` (step 2), `services/contactKeys.js` (step 2), `services/searchIndex.js` (step 5), `services/linkPreviewCrypto.js` (step 1), `hooks/useOfflineChat.js` (step 5)

Verify: `npx vitest run src/hooks/useConversation.test.jsx src/hooks/loadingRace.test.jsx`; `node e2e/smoke.mjs`, `node e2e/edithistory.mjs`

| Edge case (only those about keys) | Status | From |
|---|---|---|
| A decrypted row with its link previews opened ('link\_embeds', drawn as a guild's are; see services/linkPreviewCrypto.js), when its sender's app made some. | missing | line 47 |
| One DM conversation (with 'chatUser'): checks their keys, loads and pages the history, sends, edits and deletes, and applies live changes from the websocket. | missing | line 57 |
| Result of checking the contact's keys (see contactKeys): null while unknown, then 'trusted' \| 'verified' \| 'changed' \| 'invalid'. | missing | line 83 |
| Bumped to re-run the conversation load (e.g. after accepting a changed key). | missing | line 86 |
| Whose messages 'messages' are (the offline copy's key, 'chatKey'), and whether they came from the offline copy rather than the server. | missing | line 91 |
| Load a conversation: check the contact's keys, derive the conversation key, then fetch the newest page. | missing | line 136 |
| Never use a key straight from the server: only one that's validly signed and matches what this device has seen for this person before. | missing | line 160 |
| Skip anything already shown (e.g. overlapping pages), which would otherwise render twice under the same key. | missing | line 252 |
| A message from the websocket (already decrypted): ours or theirs in this conversation. | missing | line 266 |
| Swap the real text in before sending: our own websocket echo of this message is matched to the pending one by plaintext. | missing | line 325 |
| A message's earlier versions (EditHistoryDialog), decrypted: { versions: [{ plaintext (null if it can't be read), written\_at, edited }], edited\_at }. | missing | line 397 |
| Changes while the chat is still loading, before the listeners below can decrypt them (useCatchUp). | missing | line 451 |

### `components/Dm.jsx`

**missing** · 219 lines · Encrypting a reaction.

Needs: `services/encryptionService.js` (step 1), `voice/callClient.js`, `hooks/useConversation.js`

Screens and other JS that call it: `App.jsx`

Verify: `npx vitest run src/components/Dm.test.jsx`; `node e2e/reactions.mjs`

| Edge case (only those about keys) | Status | From |
|---|---|---|
| Dm > blocks a conversation whose keys can't be verified, without loading it | missing | unit |
| Dm > fetches and displays decrypted messages for a valid conversation | missing | unit |
| Dm > saves an edit, encrypted | missing | unit |
| Dm drafts > swaps drafts when switching conversation, and sending forgets it | missing | unit |
| Dm contact keys > derives the conversation key from the checked key, not straight from the server | missing | unit |
| Dm contact keys > binds sender and recipient when sending and when receiving | missing | unit |
| Dm contact keys > doesn't show the safety number badge unless Settings → Privacy turns it on | missing | unit |
| Dm contact keys > with Show safety numbers on, the badge opens the safety number | missing | unit |
| Dm contact keys > blocks the chat when the key changed, until the user accepts it | missing | unit |
| Dm pins > lists the pinned messages, decrypted, and unpins from the list | missing | unit |
| Dm reactions > adds an encrypted reaction bound to the message and reactor, then removes it | missing | unit |
| A changed or invalid contact key blocks the conversation until resolved. | missing | line 90 |
| The "Verified / Not verified" badge, opening the safety number: only with Settings → Privacy's Show safety numbers (off by default; the keys are pinned either way). | missing | line 162 |

### `components/Notes.jsx`

**missing** · 103 lines · Encrypting a reaction.

Needs: `services/encryptionService.js` (step 1), `hooks/useConversation.js`

Screens and other JS that call it: `App.jsx`

Verify: no test of its own; through `src/App.test.jsx`; `node e2e/notes.mjs`

### `hooks/useGroupConversation.js`

**missing** · 643 lines · The same for groups.

Needs: `services/offlineCopy.js` (step 5), `utils/ws-client.js` (step 7), `services/encryptionService.js` (step 1), `services/keyStore.js` (step 2), `services/groupCrypto.js` (step 1), `services/groupKeys.js`, `services/searchIndex.js` (step 5), `services/groupSend.js`, `services/linkPreviewCrypto.js` (step 1), `hooks/useOfflineChat.js` (step 5)

Screens and other JS that call it: `components/group/GroupDm.jsx`

Verify: no test of its own; through `src/App.test.jsx`; `node e2e/groups.mjs`, `node e2e/edithistory.mjs`

| Edge case (only those about keys) | Status | From |
|---|---|---|
| The group with fresh keys (after a membership change or a new epoch). | missing | line 103 |
| A message's link previews (services/linkPreviewCrypto.js), for its stored 'content' and text, if its sender signed them: the embeds to show, or null. | missing | line 142 |
| The quoted message is checked against its author's signature too (the server sends what it was signed with: what it replied to, whether it's an edit); a quote that doesn't check out isn't shown. | missing | line 219 |
| Searches the group on this device (services/searchIndex.js), as useConversation's. | missing | line 474 |
| A message's earlier versions (EditHistoryDialog), decrypted and checked like the message: { versions: [{ plaintext, unsigned?, unverified?, written\_at, edited }], edited\_at }. | missing | line 489 |

## Step 5: Search and the offline copy

A database of Rust's own in place of IndexedDB.

### `services/offlineCopy.js`

**missing** · 316 lines · What can be read without a connection.

Screens and other JS that call it: `components/StorageSettings.jsx`

Verify: `npx vitest run src/services/offlineCopy.test.js`; `node e2e/offline.mjs`

| Function or constant | Status |
|---|---|
| `saveDoc` | missing |
| `loadDoc` | missing |
| `saveChat` | missing |
| `loadChat` | missing |
| `checkChat` | missing |
| `offlineCopySize` | missing |
| `clearOfflineCopy` | missing |

| Behaviour or edge case | Status | From |
|---|---|---|
| offline copy of a chat > gives back what was shown, newest first in pages, without the ciphertext | missing | unit |
| offline copy of a chat > says when the start of the conversation is saved | missing | unit |
| offline copy of a chat > is null for a chat never saved | missing | unit |
| offline copy of a chat > skips messages still being sent | missing | unit |
| offline copy of a chat > follows edits and deletes in what the chat shows | missing | unit |
| offline copy of a chat > keeps older parts saved before, and drops what was deleted since in the part shown | missing | unit |
| offline copy of a chat > never passes over a gap: offline, only the newest run shows | missing | unit |
| offline copy of a chat > drops older parts the server says changed | missing | unit |
| offline copy of a chat > drops older parts edited since | missing | unit |
| offline copy of a chat > keeps nothing with the setting off | missing | unit |
| offline copy of a chat > keeps lists per account | missing | unit |
| offline copy of a chat > counts its size and forgets everything when cleared | missing | unit |
| offline copy of a chat > stores no message in the clear | missing | unit |
| Older parts of a chat are checked in ranges of this many messages. | missing | line 29 |
| Fields only the live chat needs (ciphertext the hooks already opened). | missing | line 33 |
| An empty database of that name (something opened it without making the stores): made again properly. | missing | line 49 |
| Another tab clearing the copy: let it, and open again next time. | missing | line 57 |
| Runs 'fn(stores)' in one transaction over 'names'; resolves with 'fn''s return value's 'result' (a request) or the value itself, once the transaction completes. | missing | line 69 |
| Saves a chat as its hook shows it: 'messages' (in order; pending ones are skipped) are every message from the oldest shown to now, and 'complete' says they reach the start of the conversation. | missing | line 151 |
| Runs from 'from' on are replaced; one reaching it (ids overlapping what's shown, so nothing lies between) joins the new one. | missing | line 175 |
| The chat's newest saved messages before id 'before' (null: the newest), at most 'limit', oldest first, from its newest run only. -> { messages, hasMore (older ones saved), complete (the run reaches… | missing | line 192 |
| a record that doesn't open (damaged): left out | missing | line 218 |
| Checks the parts of the chat saved before id 'below' (what the open chat already shows is up to date) against the server: 'fetchRanges([[from, to]])' -> [{ rows, edited }] (the hooks' search… | missing | line 224 |
| Ranges of up to CHECK\_ROWS saved messages, never across a run's end. | missing | line 242 |
| Measuring mustn't make the database again (opening one creates it). | missing | line 285 |

### `utils/messageSearch.js`

**partial** · 63 lines · All in Rust, as WebAssembly. A native build needs its own case folding, which the page does now.

Screens and other JS that call it: `components/ChatSearch.jsx`

Verify: `cargo test search` (in `client/core`); `npx vitest run src/utils/messageSearch.test.js`; `node e2e/dmsearch.mjs`

| Function or constant | Status |
|---|---|
| `HAS` | partial |
| `ENCRYPTED_HAS_VALUES` | partial |
| `searchHas` | partial |
| `searchText` | partial |
| `searchWords` | partial |
| `indexedWords` | partial |
| `indexMessage` | partial |
| `messageMatcher` | partial |

| Behaviour or edge case | Status | From |
|---|---|---|
| messageSearch > sees a message as guild search's server code does | partial | unit |
| messageSearch > finds what a forward forwards, and has:forward | partial | unit |
| messageSearch > never keeps an attachment key in the words | partial | unit |
| messageSearch > splits words without case or accents | partial | unit |
| messageSearch > matches like the server: prefixes, exact phrases, emoji as written | partial | unit |
| Text as words, as the server's index sees them (FTS5 unicode61, diacritics removed): letters and digits, lower case, without accents. | partial | line 13 |
| A message's text -> the words search sees: no mention ids, attachments by name (never their key-carrying links), GIFs left out, custom emoji by name, a poll's question and answers, a forward's text. | partial | line 23 |
| The search box's parameters ({ content, author\_id, mentions, has, before\_time, after\_time }) -> a test of one kept message ({ s: sender id, t: time, p: its text, n: indexedWords, h: searchHas }). | partial | line 40 |

### `services/searchIndex.js`

**partial** · 332 lines · In Rust, as WebAssembly: indexing a message, matching, scanning a segment. The storage, its encryption and keeping up with the server aren't.

Needs: `utils/messageSearch.js`

Screens and other JS that call it: `components/StorageSettings.jsx`

Verify: `cargo test search` (in `client/core`); `npx vitest run src/services/searchIndex.test.js`; `node e2e/dmsearch.mjs`

| Function or constant | Status |
|---|---|
| `PAGE` | missing |
| `searchConversation` | partial |
| `searchIndexSize` | missing |
| `clearSearchIndex` | missing |

| Behaviour or edge case | Status | From |
|---|---|---|
| searchIndex > finds words by prefix, phrases exactly, newest or oldest first, and counts them all | partial | unit |
| searchIndex > reads the history once, then only what is new | missing | unit |
| searchIndex > drops deleted messages and finds edits made since | missing | unit |
| searchIndex > reads a changed range again when it was the only one, or the newest | missing | unit |
| searchIndex > carries on where an interrupted read stopped | missing | unit |
| searchIndex > skips rows it cannot read but still counts them for changes | missing | unit |
| searchIndex > keeps nothing readable on the disk | missing | unit |
| searchIndex > keeps no copy with the setting off, reading everything each time | missing | unit |
| searchIndex > keeps conversations apart, and forgets them all on clearing | missing | unit |
| searchIndex > filters by author, mention and has: | partial | unit |
| Binds a segment to its place, so one can't be passed off as another. | missing | line 86 |
| One conversation at a time (across tabs too, where the browser can), so two syncs don't write the same ranges. | missing | line 109 |
| Reads the conversation's messages with ids in (low, high) (high: Infinity for the newest), newest first, a page at a time, calling 'onChunk({ from, to, rows, edited, entries })' for each run of about… | missing | line 127 |
| Brings the device's copy of 'source' up to date: the newest messages, ranges that changed on the server (deleted or edited messages), gaps left by an interrupted read, then older history. | missing | line 161 |
| Ranges that changed since they were read. | missing | line 193 |
| Reads the segments of 'conv' in order (newest first if 'desc'), a few at a time, calling 'visit(bytes)' for each (openSegment). | missing | line 223 |
| Collects matches: the total, and the first 'limit' in the order they're visited ('keepLast': the last 'limit', for the oldest first when visiting newest first). | missing | line 246 |
| A stored segment (entries oldest first), newest first if 'desc': only what's kept is parsed. | missing | line 264 |
| Nothing kept: read it all again, newest first, keeping only matches. | missing | line 287 |
| Measuring mustn't make the database again (opening one creates it). | missing | line 309 |

### `utils/searchQuery.js`

**partial** · 126 lines · In Rust, as WebAssembly: splitting what's typed, quoting, what's at the caret. The suggestions can stay in JS.

Screens and other JS that call it: `components/MessageSearch.jsx`

Verify: `cargo test search` (in `client/core`); `npx vitest run src/utils/searchQuery.test.js`; `node e2e/dmsearch.mjs`, `node e2e/search.mjs`

| Function or constant | Status |
|---|---|
| `SEARCH_KEYS` | missing |
| `HAS_VALUES` | missing |
| `quoteValue` | partial |
| `DAY_KEYS` | missing |
| `dateInsert` | missing |
| `parseSearch` | partial |
| `searchContext` | partial |
| `searchSuggestions` | missing |

| Behaviour or edge case | Status | From |
|---|---|---|
| parseSearch > turns filters into ids and leaves the words | missing | unit |
| parseSearch > finds people by display name when only one has it, quoted with spaces | missing | unit |
| parseSearch > reports what it doesn't know | missing | unit |
| parseSearch > keeps quoted phrases and ignores empty filters | partial | unit |
| parseSearch > turns before: and after: into times, that day left out | missing | unit |
| parseSearch > doesn't take a word that only contains a filter | partial | unit |
| suggestions > offers the filters in an empty box or for a word that starts one | partial | unit |
| suggestions > offers values for the filter at the caret | partial | unit |
| fewer filters (DMs and groups) > leaves out in: and has:embed | missing | unit |
| How a value is written in the box (quoted if it has spaces or quotes). | missing | line 19 |
| The member called 'name': by username, else by display name if only one has it. | missing | line 24 |
| What picking 'day' in before:'s or after:'s calendar writes: the date as dates are shown (Settings → Date & time), or 2026-10-27 if that wouldn't read back as the same day. | missing | line 35 |
| What to suggest for the word the caret is at the end of: { kind: 'keys', prefix } (the filters, for an empty box or a word that starts one), { kind: 'from' \| 'mentions' \| 'in' \| 'has' \| 'before' \|… | partial | line 89 |
| Dates are picked from a calendar instead (SearchDatePicker, dateInsert). | missing | line 115 |

### `hooks/useOfflineChat.js`

**missing** · 63 lines · Saving what a chat shows.

Needs: `services/offlineCopy.js`

Verify: no test of its own; through `src/hooks/useConversation.test.jsx`; `node e2e/offline.mjs`

## Step 6: Files

Encrypting and decrypting big files outside the page. The desktop app serves the page its own addresses already, so video wouldn't need the service worker.

### `services/attachmentUpload.js`

**missing** · 131 lines · Encrypting and sending, in parts, with progress.

Needs: `utils/api.js` (step 7), `services/chunkedAttachment.js` (step 1), `services/attachmentCrypto.js` (step 1)

Screens and other JS that call it: `components/ShareDialog.jsx`, `components/documents/DocumentEditor.jsx`, `components/events/EventEditor.jsx`, `hooks/useAttachmentDrafts.js`, `services/shareService.js`

Verify: `npx vitest run src/services/attachmentUpload.test.js`; `node e2e/uploads.mjs`, `node e2e/largeuploads.mjs`

| Function or constant | Status |
|---|---|
| `DEFAULT_MAX_UPLOAD_BYTES` | missing |
| `maxAttachmentBytes` | missing |
| `uploadAttachment` | missing |

| Behaviour or edge case | Status | From |
|---|---|---|
| uploadAttachment > sends a small file in one request, encrypted in chunks, with its thumbnail | missing | unit |
| uploadAttachment > sends a big file in parts that put back together decrypt to it, retrying a failed part | missing | unit |
| uploadAttachment > abandons the upload when a part keeps failing | missing | unit |
| maxAttachmentBytes > leaves room for the encryption within the limit | missing | unit |
| Up to this much ciphertext goes in one request; more goes in parts (the server's PART\_BYTES each), a few at a time, so only those parts are ever in memory. | missing | line 10 |
| PUTs 'body' to 'url'; 'onProgress(bytes)' hears how much of it has gone. | missing | line 22 |
| Ask for an opaque binary upload so the object's content type doesn't leak what it is. | missing | line 41 |
| Encrypts and uploads a big file in parts (the server's multipart routes), each part the ciphertext of a run of whole chunks, PARALLEL\_PARTS at a time. | missing | line 49 |
| the other workers stop after their part | missing | line 92 |

### `services/attachmentCache.js`

**missing** · 173 lines · Decrypted files at hand.

Needs: `services/chunkedAttachment.js` (step 1), `services/attachmentCrypto.js` (step 1)

Screens and other JS that call it: `components/Attachment.jsx`, `components/Composer.jsx`, `components/VideoPlayer.jsx`, `components/documents/DocumentEditor.jsx`, `components/events/EventEditor.jsx`, `documents/editorSetup.js`, `hooks/useAttachmentSrc.js`, `utils/imageGallery.js`

Verify: `npx vitest run src/services/attachmentCache.test.js`; `node e2e/uploads.mjs`, `node e2e/draftviewer.mjs`

| Function or constant | Status |
|---|---|
| `pinObjectUrl` | missing |
| `unpinObjectUrl` | missing |
| `getCachedAttachment` | missing |
| `seedAttachmentCache` | missing |
| `MAX_DOWNLOAD_BYTES` | missing |
| `loadDecryptedAttachment` | missing |
| `stillType` | missing |
| `loadDecryptedPoster` | missing |
| `getCachedPoster` | missing |

| Behaviour or edge case | Status | From |
|---|---|---|
| loadDecryptedAttachment: sizes it trusts > refuses a file whose sender claims it's bigger than any file can be, without downloading | missing | unit |
| loadDecryptedAttachment: sizes it trusts > refuses one the server says is bigger, before reading it | missing | unit |
| loadDecryptedAttachment: sizes it trusts > stops a download without a length once it goes past the limit | missing | unit |
| The same entries once decrypted, readable synchronously so a remounted attachment can render straight away instead of flashing its loading state. | missing | line 8 |
| The size of each entry's file (decrypted files are held by the browser, in memory or on disk), so a few big ones don't stay for the whole session. | missing | line 11 |
| Object URLs in use outside the cache (a video playing on in the corner, services/floatingVideo.js): dropped from the cache, they're revoked only once let go. | missing | line 42 |
| Lets the sender reuse the local copy of a file they just uploaded instead of downloading and decrypting it again. | missing | line 65 |
| No stored file is bigger than the largest File size limit (Settings → Admin): a download claiming more (the server's Content-Length, or the sender's 's=') is refused before anything is allocated, and… | missing | line 72 |
| Resolves to an object URL of the decrypted file. | missing | line 130 |
| Don't cache failures, so a later render can retry. | missing | line 141 |
| A v2 video's poster or a v1 image's thumbnail (a small still, 'p='), as an object URL. | missing | line 159 |

### `services/mediaStreamWorker.js`

**missing** · 231 lines · The service worker's half.

Needs: `services/chunkedAttachment.js` (step 1)

Screens and other JS that call it: `service-worker.js`

Verify: `npx vitest run src/services/mediaStreamWorker.test.js`; `node e2e/video.mjs`

| Function or constant | Status |
|---|---|
| `MEDIA_PATH` | missing |
| `MEDIA_META` | missing |
| `MEDIA_PING` | missing |
| `MEDIA_FAILED` | missing |
| `MEDIA_SAVING` | missing |
| `isMediaRequest` | missing |
| `parseRange` | missing |
| `attachmentDisposition` | missing |
| `handleMediaFetch` | missing |

| Behaviour or edge case | Status | From |
|---|---|---|
| parseRange > reads the browser's Range headers | missing | unit |
| parseRange > refuses what it can't serve | missing | unit |
| To the page: streaming this id failed (a download or a chunk that didn't decrypt), so it can fall back to downloading the whole file, rather than blaming the video's format. | missing | line 22 |
| Chunks fetched per request: few at first (a quick start, also after a seek), then more. | missing | line 28 |
| Recently decrypted chunks, per video: players re-read (the start again after reading the index at the end, a little before a seek point), and those needn't be downloaded twice. | missing | line 101 |
| The plaintext bytes [start, end] of a video, fetched and decrypted only as the player reads them (no read-ahead of our own: the player's buffering decides. Tried 2026-10-08: 4 MB more ahead only… | missing | line 109 |
| Up to 'batch' chunks, stopping short of one already here. | missing | line 150 |
| A store that ignores Range would send the whole file for every piece: give up, and the page falls back to downloading it once. | missing | line 164 |

### `services/videoStream.js`

**missing** · 100 lines · The page's half of playing an encrypted video.

Needs: `services/mediaStreamWorker.js`

Screens and other JS that call it: `components/Attachment.jsx`

Verify: no test of its own; through `src/components/Attachment.test.jsx`, `src/services/attachmentSave.test.js`; `node e2e/video.mjs`

| Function or constant | Status |
|---|---|
| `canStream` | missing |
| `canDownloadThroughWorker` | missing |
| `streamUrl` | missing |
| `streamStatus` | missing |
| `isStreamUrl` | missing |
| `streamFailed` | missing |
| `releaseStream` | missing |

| Behaviour or edge case | Status | From |
|---|---|---|
| What the worker can do: { stream, download }, all false without an answer. | missing | line 28 |
| After a &lt;video> playing 'url' failed: whether streaming was the problem (the worker failed, or never served it), rather than a video the browser can't play. | missing | line 83 |

### `services/attachmentSave.js`

**missing** · 99 lines · Saving a big file as it decrypts.

Needs: `services/chunkedAttachment.js` (step 1), `services/attachmentCache.js`, `services/videoStream.js`

Screens and other JS that call it: `components/Attachment.jsx`

Verify: `npx vitest run src/services/attachmentSave.test.js`; `node e2e/desktopdownloads.mjs`, `node e2e/largeuploads.mjs`

| Function or constant | Status |
|---|---|
| `STREAM_SAVE_MIN_BYTES` | missing |
| `decryptedFileStream` | missing |
| `saveAttachment` | missing |

| Behaviour or edge case | Status | From |
|---|---|---|
| saveAttachment > decrypts a download as it arrives | missing | unit |
| saveAttachment > saves what is already decrypted straight away | missing | unit |
| saveAttachment > downloads small files and old v1 ones whole | missing | unit |
| saveAttachment > saves a big one into Downloads on Android, as it decrypts | missing | unit |
| saveAttachment > writes a big one piece by piece in the desktop app, deleting it if the download fails | missing | unit |
| saveAttachment > does nothing when the Save dialog is cancelled | missing | unit |
| saveAttachment > falls back to the whole file in a browser without a worker that can save | missing | unit |
| From this size, a v2 file is saved as it downloads; smaller ones are kept decrypted (opened again at once) and show their progress in the app. | missing | line 18 |
| The browser keeps downloading once it has the response; the frame only has to last till then. | missing | line 82 |
| Saves the attachment 'url' ('meta', parsed by parseAttachmentUrl) as 'name'. | missing | line 87 |

## Step 7: The connection (last, and only if it earns it)

The desktop app already keeps the login out of the page on the built-in server, so moving the requests gains the least of all the steps. Measure first.

### `utils/api.js`

**missing** · 107 lines · Sending requests. The calls themselves don't change.

Needs: `services/offlineCopy.js` (step 5)

Screens and other JS that call it: `App.jsx`, `AuthProvider.jsx`, `components/AdminSettings.jsx`, `components/ConnectionStrip.jsx`, `components/DeviceSettings.jsx`, `components/Layout.jsx`, `components/PendingApproval.jsx`, `components/StorageAdmin.jsx`, `components/TermsGate.jsx`, `components/VoiceRegionsAdmin.jsx`, `hooks/useAdminAlerts.js`, `hooks/useBlocksSync.js`, `hooks/useInbox.js`, `hooks/useIsAdmin.js` and 25 more

Verify: `npx vitest run src/utils/api.test.js`; `node e2e/smoke.mjs`, `node e2e/offline.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| api token renewal > stores a renewed token | missing | unit |
| api token renewal > leaves the token alone without one | missing | unit |
| api token renewal > does not bring a token back after logging out | missing | unit |
| api token renewal > ignores a renewal of a different login | missing | unit |
| the login cookie > names the session and sends the cookie, with no Authorization | missing | unit |
| the login cookie > logged out, asks for the cookie when logging in | missing | unit |
| the login cookie > a 409 login\_changed reloads onto the newer login another tab saved, only then | missing | unit |
| api login token > sends the saved token | missing | unit |
| api login token > keeps a token the request names | missing | unit |
| api and the offline copy > saves the lists' answers for the account, and gives them back offline only | missing | unit |
| api and the offline copy > never stands in for a server that refuses | missing | unit |
| api and the offline copy > starts offline mode from the first /profile, and 'never' always asks the server | missing | unit |
| api and the offline copy > keeps only the lists, never another account's or after logging out | missing | unit |
| The Android app makes the requests itself, with the login it keeps (utils/androidApi.js). | missing | line 12 |
| The server sends a new login token once the current one is a day old (server/auth.js), so a session lasts as long as the app is used. | missing | line 35 |
| (A login in the cookie is renewed in the cookie: nothing for the page to do.) A 409 'login\_changed' says another login replaced this page's: if the device has another one saved, the page reloads with… | missing | line 49 |
| The offline copy's lists (services/offlineCopy.js): these GETs' answers are saved, for the account the request was sent as, and given back when the server can't be reached, in offline mode only… | missing | line 67 |
| Not after a logout (the copy is gone) or once someone else has logged in. | missing | line 89 |

### `utils/ws-client.js`

**missing** · 659 lines · The socket: reconnecting, pings, presence. What each message does stays.

Needs: `utils/api.js`

Screens and other JS that call it: `App.jsx`, `components/AdminReports.jsx`, `components/AdminSettings.jsx`, `components/ConnectionStrip.jsx`, `components/Layout.jsx`, `components/Login.jsx`, `components/PendingApproval.jsx`, `components/UserPanel.jsx`, `components/events/EventEmbed.jsx`, `components/guild/GuildView.jsx`, `components/guild/TaskDetail.jsx`, `components/guild/ThreadList.jsx`, `components/guild/ThreadPane.jsx`, `documents/documentCollab.js` and 18 more

Verify: `npx vitest run src/utils/ws-client.test.js`; `node e2e/stalelogout.mjs`, `node e2e/voicecatchup.mjs`

| Function or constant | Status |
|---|---|
| `getConnectionState` | missing |
| `onConnectionState` | missing |
| `setActiveChat` | missing |
| `setSideChat` | missing |
| `setOwnActivities` | missing |
| `checkConnection` | missing |
| `connectWebSocket` | missing |
| `reconnectNow` | missing |
| `closeWebSocket` | missing |
| `onNotification` | missing |
| `refreshPresence` | missing |
| `onNewDm` | missing |
| `onDmRead` | missing |
| `onDeleteDm` | missing |
| `onEditDm` | missing |
| `onReactionAdd` | missing |
| `onReactionRemove` | missing |
| `onDmPin` | missing |
| `onDmLinkPreviews` | missing |
| `onGuildEvent` | missing |
| `onCallEvent` | missing |
| `onConversationSettings` | missing |
| `onPreferences` | missing |
| `onBlocks` | missing |
| `onFriends` | missing |
| `onReportsChanged` | missing |
| `onAdminAlerts` | missing |
| `SUSPENDED_NOTICE` | missing |
| `onDictionary` | missing |
| `onEmojiUsage` | missing |
| `onLoggedOutElsewhere` | missing |
| `onLoginReplaced` | missing |
| `onAccountApproved` | missing |
| `onSignupRequests` | missing |
| `onTesterRequests` | missing |
| `onGroupEvent` | missing |
| `onBotDmEvent` | missing |

| Behaviour or edge case | Status | From |
|---|---|---|
| connectWebSocket > does nothing when no token is stored | missing | unit |
| connectWebSocket > opens a socket and sends an identify message once connected | missing | unit |
| logged in by cookie > identifies with a one-time ticket from the API, never a token | missing | unit |
| logged in by cookie > takes the ticket being refused for the login as logged out, anything else as a retry | missing | unit |
| logged in by cookie > asks again when the server did not know the ticket (4001), without logging out | missing | unit |
| logged in by cookie > does not open a second socket if already connected | missing | unit |
| message routing > routes new\_dm events only to new-dm listeners | missing | unit |
| message routing > routes delete\_dm events to delete listeners | missing | unit |
| message routing > routes edit\_dm events to edit listeners | missing | unit |
| message routing > keeps online status from the snapshot and user\_status events | missing | unit |
| message routing > ignores malformed messages without throwing | missing | unit |
| message routing > lets a listener unsubscribe itself | missing | unit |
| closeWebSocket > closes the socket and clears listeners | missing | unit |
| closeWebSocket > cancels a pending reconnect attempt | missing | unit |
| reconnect behavior > attempts to reconnect 3s after an unexpected close | missing | unit |
| reconnect behavior > logs out once when logged out elsewhere, and does not reconnect | missing | unit |
| reconnect behavior > logs out when the server refuses the token | missing | unit |
| reconnect behavior > reloads onto a new login saved meanwhile instead of logging out | missing | unit |
| reconnect behavior > still logs out when the saved token is the same login renewed | missing | unit |
| checkConnection > does nothing until the server has answered a ping (an older server does not) | missing | unit |
| checkConnection > keeps a socket that answers | missing | unit |
| checkConnection > gives up a socket that doesn't answer and connects again, coming back online | missing | unit |
| presence > reports the open chat whenever it changes | missing | unit |
| presence > closes the open chat's notifications, here and when it was read elsewhere | missing | unit |
| presence > re-sends presence periodically so the server knows it is still current | missing | unit |
| presence > reports going idle after ten minutes without input | missing | unit |
| presence > stops sending presence once closed | missing | unit |
| When the socket next tries to reconnect (ms), while one is waiting (the connection strip). | missing | line 48 |
| Presence: tells the server whether this client is on screen and which conversation it shows, so it can skip push notifications for a chat the user is already reading. | missing | line 67 |
| The desktop app gets its notifications here instead of by web push (see onNotification). | missing | line 92 |
| It drops reactions it shouldn't show (services/pushNotifications.js), so the server sends it those in encrypted chats too, which browsers never get (server/push.js). | missing | line 94 |
| Input (or coming back to the app): active again, which the server hears at once if this device had gone idle. | missing | line 100 |
| A chat on screen also takes its notifications on this device down (what the server's 'notification\_clear' can't reach: a browser that wasn't open when the chat was read elsewhere). | missing | line 108 |
| This device's activities (the desktop app's Rich Presence, hooks/useDesktopApp.js), shared on this socket ([]: none). | missing | line 129 |
| A phone that slept or changed network can keep a socket that looks open but is dead (the server dropped it long ago), and the browser may not notice for minutes, meanwhile getting no events at all. | missing | line 161 |
| A login kept in the cookie can't reach the socket's host (server/auth.js): the page asks the API for a one-time ticket and identifies with that. | missing | line 209 |
| Still connecting for this login (Login connects, then Layout mounts at once when the login was on a page of the app, such as a link to a chat): a second socket would take 'ws' from it before its… | missing | line 234 |
| Presence first, so the server already knows this device's status when it identifies. | missing | line 252 |
| A deleted message's video stops, before its chat takes the message off the page (which would otherwise hand a playing video to the corner). | missing | line 270 |
| The login page says why (Login.jsx), once. | missing | line 348 |
| Identified: from now on chats' events come this way. | missing | line 376 |
| A socket closed on purpose (logout) or already replaced: nothing to do. | missing | line 392 |
| The server refused this login (logged out from another device, the account deleted, or the token no longer valid): no point reconnecting with it. | missing | line 397 |
| Try to reconnect after short delay | missing | line 407 |
| The connection strip's Try now: reconnect at once instead of waiting. | missing | line 425 |
| Tells the server again whether to send this device notifications (after turning them on or off). | missing | line 477 |
| Set (sessionStorage) when this account was just suspended: { reason }, for the login page. | missing | line 583 |
| Admins: someone asked to join the Android app's test, or another admin dealt with a request. | missing | line 624 |
| Once per socket: the server says so, then closes it. | missing | line 630 |
| The socket's login ended, but another one is saved now: this page slept (a background tab, a laptop's lid) while another tab logged out and in again. | missing | line 634 |

## Requests and messages that carry ciphertext or keys

What Rust reads or writes the contents of. Every other request goes through unchanged. Verify each with the module's tests above, and that the server still sees only ciphertext with `node e2e/groupnames.mjs` and `node e2e/dmsearch.mjs`.

| Method | Path | From | Status |
|---|---|---|---|
| `GET` | `/dm-get-unread` | `components/Layout.jsx`:274 | missing |
| `PUT` | `/emoji-usage` | `emoji/emojiUsage.js`:159 | missing |
| `GET` | `/emoji-usage` | `emoji/emojiUsage.js`:198 | missing |
| `GET` | `/upload_file` | `services/attachmentUpload.js`:43 | missing |
| `POST` | `/upload_file/multipart` | `services/attachmentUpload.js`:54 | missing |
| `POST` | `/upload_file/multipart/:name/parts/:index` | `services/attachmentUpload.js`:67 | missing |
| `POST` | `/upload_file/multipart/:name/complete` | `services/attachmentUpload.js`:90 | missing |
| `DELETE` | `/upload_file/multipart/:name` | `services/attachmentUpload.js`:93 | missing |
| `GET` | `/dm-calls/current` | `services/callService.js`:7 | missing |
| `POST` | `/dm-calls` | `services/callService.js`:12 | missing |
| `POST` | `/dm-calls/:callId/accept` | `services/callService.js`:17 | missing |
| `POST` | `/dm-calls/:callId/decline` | `services/callService.js`:21 | missing |
| `DELETE` | `/dm-calls/:callId` | `services/callService.js`:25 | missing |
| `POST` | `/group-dms/:groupId/call` | `services/callService.js`:30 | missing |
| `GET` | `/dms-list` | `services/dmService.js`:4 | missing |
| `GET` | `/dm-messages/:userId` | `services/dmService.js`:9 | missing |
| `POST` | `/dm-messages/:userId/ranges` | `services/dmService.js`:16 | missing |
| `POST` | `/dm-send` | `services/dmService.js`:23 | missing |
| `POST` | `/dm-mark-read/:userId` | `services/dmService.js`:35 | missing |
| `POST` | `/dm-reactions` | `services/dmService.js`:50 | missing |
| `DELETE` | `/dm-reactions/:reactionId` | `services/dmService.js`:55 | missing |
| `PUT` | `/update-message/:messageId` | `services/dmService.js`:60 | missing |
| `GET` | `/dm-messages/:messageId/edits` | `services/dmService.js`:66 | missing |
| `PUT` | `/dm-messages/:messageId/link-previews` | `services/dmService.js`:71 | missing |
| `GET` | `/dm-pins/:userId` | `services/dmService.js`:80 | missing |
| `GET` | `/group-dms` | `services/groupService.js`:7 | missing |
| `GET` | `/group-dms/:groupId` | `services/groupService.js`:12 | missing |
| `POST` | `/group-dms` | `services/groupService.js`:16 | missing |
| `PATCH` | `/group-dms/:groupId` | `services/groupService.js`:22 | missing |
| `GET` | `/group-dms/:groupId/pictures/:pictureId` | `services/groupService.js`:27 | missing |
| `POST` | `/group-dms/:groupId/log` | `services/groupService.js`:31 | missing |
| `POST` | `/group-dms/:groupId/epochs` | `services/groupService.js`:35 | missing |
| `GET` | `/group-dms/:groupId/messages` | `services/groupService.js`:39 | missing |
| `POST` | `/group-dms/:groupId/messages/ranges` | `services/groupService.js`:44 | missing |
| `POST` | `/group-dms/:groupId/messages` | `services/groupService.js`:49 | missing |
| `PUT` | `/group-dm-messages/:messageId` | `services/groupService.js`:53 | missing |
| `GET` | `/group-dm-messages/:messageId/edits` | `services/groupService.js`:59 | missing |
| `PUT` | `/group-dm-messages/:messageId/link-previews` | `services/groupService.js`:64 | missing |
| `DELETE` | `/group-dm-messages/:messageId` | `services/groupService.js`:68 | missing |
| `POST` | `/group-dm-messages/:messageId/reactions` | `services/groupService.js`:72 | missing |
| `DELETE` | `/group-dm-reactions/:reactionId` | `services/groupService.js`:76 | missing |
| `POST` | `/group-dms/:groupId/read` | `services/groupService.js`:81 | missing |
| `POST` | `/group-dms/:groupId/read` | `services/groupService.js`:86 | missing |
| `GET` | `/group-dms/:groupId/pins` | `services/groupService.js`:90 | missing |
| `PUT` | `/dictionary` | `spellcheck/personalDictionary.js`:99 | missing |
| `GET` | `/dictionary` | `spellcheck/personalDictionary.js`:126 | missing |
| `POST` | `/initiatelogin` | `services/authService.js`:67 | missing |
| `POST` | `/initiateregister` | `services/authService.js`:129 | missing |
| `POST` | `/initiatelogin` | `services/authService.js`:208 | missing |
| `POST` | `/change-password` | `services/authService.js`:228 | missing |
| `POST` | `/two-factor/enable` | `services/authService.js`:280 | missing |
| `POST` | `/two-factor/disable` | `services/authService.js`:285 | missing |
| `POST` | `/two-factor/backup-codes` | `services/authService.js`:291 | missing |
| `POST` | `/recover/start` | `services/authService.js`:335 | missing |

| Websocket message | Read by | Status |
|---|---|---|
| `new_dm`, `edit_dm`, `dm_link_previews` | `hooks/useConversation.js` | missing |
| `reaction_add` | `hooks/useConversation.js` | missing |
| `group_dm_message_new`, `group_dm_message_edit`, `group_dm_message_link_previews`, `group_dm_reaction_add` | `hooks/useGroupConversation.js` | missing |
| `group_dm_add`, `group_dm_update`, `group_dm_epoch` | `services/groupKeys.js` | missing |
| `call_incoming`, `call_update` | `voice/callClient.js` | missing |
| `notification` | `services/pushNotifications.js` | missing |
| `dictionary` | `spellcheck/personalDictionary.js` | missing |
| `emoji_usage` | `emoji/emojiUsage.js` | missing |

## What stays JavaScript

545 modules, on every platform. The last column names what they use that moves: the call may change there, nothing else.

### Routes

All **stay** as they are, on every platform.

| Path | What | Source |
|---|---|---|
| `/` | Logged in: the last chat open (`lastChat`), else `/dm`. Logged out: the login page | `App.jsx` |
| `/dm` | The DM list; on a computer the newest conversation, else Friends | `components/Dm.jsx` |
| `/dm/:id` | A DM with a person | `components/Dm.jsx` |
| `/dm/notes` | Your notes | `components/Notes.jsx` |
| `/dm/friends` | Friends | `components/Friends.jsx` |
| `/dm/g/:groupId` | A group DM | `components/group/GroupDm.jsx` |
| `/dm/b/:dmId` | A conversation with a bot | `components/BotDm.jsx` |
| `/guild/:guildId/:channelId?` | A guild, by its channel's kind: text, voice, list, documents. No channel: the one last open there | `components/guild/GuildView.jsx` |
| `/invite/:code` | An invite to a guild (logged out: the login page first, then the invite) | `components/guild/InvitePage.jsx` |
| `/join/:code` | An invite to the app: the sign-up form with it filled in (logged in: goes to `/`) | `App.jsx` |
| `/settings/*` | Settings: a page per category, `#subsection` scrolls to one | `components/Settings.jsx` |
| `/developers` | Your applications | `components/developers/DeveloperPortal.jsx` |
| `/developers/applications/:appId` | One application | `components/developers/ApplicationPage.jsx` |
| `/oauth2/authorize` | Adding a bot to a guild, or Login with Voicaw (logged out: the login page first) | `components/developers/AuthorizePage.jsx` |
| `*` | Anything else goes to `/` | `App.jsx` |

### Foundations

| Module | Lines | Uses from the steps |
|---|---:|---|
| `contexts.js` | 48 |  |
| `utils/mobilePanes.js` | 34 |  |
| `utils/overlayHistory.js` | 89 |  |
| `utils/phoneHistory.js` | 43 |  |
| `utils/lastChat.js` | 63 |  |
| `utils/locale.js` | 19 |  |
| `i18n/core.js` | 67 |  |
| `i18n/index.js` | 39 |  |
| `utils/dateFormat.js` | 183 |  |
| `utils/offlineMode.js` | 36 |  |
| `services/settingsStore.js` | 48 |  |
| `utils/server.js` | 164 |  |
| `utils/android.js` | 163 |  |
| `utils/androidApi.js` | 117 |  |
| `utils/loginToken.js` | 203 |  |
| `utils/privacy.js` | 78 |  |
| `utils/connection.js` | 49 |  |
| `utils/errors.js` | 114 |  |
| `utils/desktop.js` | 62 |  |
| `sounds/soundList.js` | 81 |  |
| `voice/pushToTalkKeys.js` | 71 |  |
| `voice/userVolumes.js` | 101 |  |
| `voice/videoSettings.js` | 78 |  |
| `voice/streamSettings.js` | 109 |  |
| `voice/streamViewSettings.js` | 50 |  |
| `utils/keepScreenOn.js` | 27 |  |
| `utils/pdf.js` | 14 |  |
| `utils/epub.js` | 10 |  |
| `utils/fileTypeFromName.js` | 11 |  |
| `utils/zip.js` | 125 |  |
| `services/epub/epubPackage.js` | 188 |  |
| `services/epub/imageType.js` | 13 |  |
| `utils/copyId.js` | 36 |  |
| `utils/permissions.js` | 160 |  |
| `utils/levels.js` | 53 |  |
| `utils/menuPlacement.js` | 24 |  |
| `utils/keyboardViewport.js` | 147 |  |
| `utils/useVisualViewport.js` | 36 |  |
| `utils/virtualKeyboard.js` | 30 |  |
| `utils/reactionPickerPosition.js` | 16 |  |
| `services/toasts.js` | 67 |  |
| `utils/webhookUrl.js` | 9 |  |
| `utils/formatBytes.js` | 15 |  |
| `utils/pipPrefs.js` | 45 |  |
| `utils/youtube.js` | 17 |  |
| `utils/messageDoubleClick.js` | 67 |  |
| `utils/timestamps.js` | 64 |  |
| `utils/spellcheck.js` | 113 |  |
| `utils/timePhrase.js` | 204 |  |
| `utils/plainText.js` | 11 |  |
| `utils/flashRow.js` | 17 |  |
| `utils/messageDisplay.js` | 64 |  |
| `utils/sidebarWidth.js` | 47 |  |
| `utils/swallowNextClick.js` | 13 |  |
| `utils/pageEmbed.js` | 151 |  |
| `utils/faviconDot.js` | 79 |  |
| `utils/keyboardHeight.js` | 30 |  |
| `utils/botPermissions.js` | 89 |  |
| `utils/appUpdate.js` | 229 |  |
| `utils/theme.js` | 205 |  |
| `i18n/worker.js` | 25 |  |
| `utils/nativeContextMenu.js` | 27 |  |

### Encryption, message formats, the API client

| Module | Lines | Uses from the steps |
|---|---:|---|
| `utils/presence.js` | 112 |  |
| `utils/activities.js` | 106 |  |
| `utils/profiles.js` | 110 |  |
| `voice/noise/gate.js` | 74 |  |
| `voice/deviceStreamSound.js` | 36 |  |
| `voice/audioSettings.js` | 204 |  |
| `utils/commandOptions.js` | 158 |  |
| `utils/botComponents.js` | 130 |  |
| `services/groupService.js` | 96 | `api.js` |
| `utils/saveFile.js` | 95 |  |
| `services/voiceService.js` | 34 | `api.js` |
| `voice/holdMicrophone.js` | 62 |  |
| `services/dmService.js` | 87 | `api.js` |
| `services/callService.js` | 32 | `api.js` |
| `utils/pollMarkup.js` | 360 |  |
| `utils/forwardMarkup.js` | 53 |  |
| `services/voiceMessage.js` | 227 | `chunkedAttachment.js` |
| `utils/attachmentMarkup.js` | 119 | `attachmentCrypto.js` |
| `services/draftStore.js` | 74 |  |
| `services/unsentStore.js` | 43 |  |
| `services/forwardStore.js` | 32 |  |
| `utils/mediaBox.js` | 19 |  |
| `services/epub/epubCover.js` | 42 |  |
| `services/pdf/pdfjs.js` | 86 |  |
| `services/pdf/pdfPreview.js` | 53 |  |
| `utils/mediaDimensions.js` | 198 |  |
| `utils/guildDisplay.js` | 168 |  |
| `services/guildService.js` | 693 | `api.js` |
| `utils/channelMutes.js` | 28 |  |
| `emoji/customEmoji.js` | 60 |  |
| `utils/groupDisplay.js` | 12 |  |
| `emoji/emojiSheets.js` | 73 |  |
| `emoji/twemojiFile.js` | 11 |  |
| `utils/reactions.js` | 28 |  |
| `services/historyImport/importService.js` | 37 | `api.js` |
| `services/reportService.js` | 32 | `api.js` |
| `utils/eventRecurrence.js` | 288 |  |
| `utils/eventCalendar.js` | 235 |  |
| `utils/eventDisplay.js` | 155 |  |
| `utils/inviteLinks.js` | 47 |  |
| `utils/gifMarkup.js` | 24 |  |
| `utils/preferences.js` | 73 | `api.js` |
| `utils/linkPreviews.js` | 96 |  |
| `utils/mentions.js` | 125 |  |
| `utils/remarkDiscord.js` | 205 |  |
| `services/linkPreviewService.js` | 48 |  |
| `utils/latestUnread.js` | 27 |  |
| `services/typingService.js` | 48 | `api.js` |
| `utils/messageOrder.js` | 16 |  |
| `services/pdf/pdfjsData.js` | 48 |  |
| `services/loginCookie.js` | 20 | `api.js` |

### Websocket, push, service worker

| Module | Lines | Uses from the steps |
|---|---:|---|
| `hooks/useAuth.js` | 9 |  |
| `utils/voiceStreams.js` | 77 |  |
| `utils/typing.js` | 68 |  |
| `services/pushSecret.js` | 38 |  |
| `services/cornerSlot.js` | 63 |  |
| `utils/videoPlayer.js` | 101 |  |
| `services/floatingVideo.js` | 218 |  |
| `sounds/sounds.js` | 381 |  |
| `utils/catchUp.js` | 91 |  |
| `services/pushService.js` | 226 | `api.js`, `ws-client.js` |
| `utils/blocks.js` | 67 | `api.js` |
| `utils/friends.js` | 87 | `api.js` |
| `utils/adminUsers.js` | 31 | `api.js` |
| `hooks/usePresence.js` | 9 |  |
| `hooks/useActivities.js` | 9 |  |
| `utils/adminAlerts.js` | 23 |  |
| `services/callNotificationActions.js` | 23 |  |
| `hooks/useCatchUp.js` | 60 |  |
| `android/notifyPage.js` | 56 | `pushNotifications.js` |
| `service-worker.js` | 217 | `pushNotifications.js`, `mediaStreamWorker.js` |

### Emoji and spellcheck

| Module | Lines | Uses from the steps |
|---|---:|---|
| `emoji/emojiContext.js` | 9 |  |
| `emoji/emojiIndex.js` | 159 |  |
| `emoji/customEmojiContext.js` | 10 |  |
| `spellcheck/dictionaries.js` | 14 |  |
| `spellcheck/checker.js` | 143 | `personalDictionary.js` |
| `spellcheck/words.js` | 43 |  |
| `spellcheck/spellcheckPlugin.js` | 130 |  |
| `emoji/emojiAutocomplete.js` | 65 | `emojiUsage.js` |
| `emoji/quickReactions.js` | 47 | `emojiUsage.js` |
| `emoji/rehypeTwemoji.js` | 76 |  |
| `hooks/useDictionarySync.js` | 9 | `personalDictionary.js` |
| `hooks/useEmojiUsageSync.js` | 9 | `emojiUsage.js` |
| `emoji/EmojiProvider.jsx` | 21 |  |
| `spellcheck/rankSuggestions.js` | 33 |  |
| `spellcheck/spellWorker.js` | 34 |  |

### Shared pieces of interface

| Module | Lines | Uses from the steps |
|---|---:|---|
| `components/Icon.jsx` | 32 |  |
| `components/guild/GuildIcon.jsx` | 22 |  |
| `utils/letterAvatar.js` | 46 |  |
| `components/Avatar.jsx` | 28 |  |
| `components/guild/Modal.jsx` | 31 |  |
| `hooks/useBackCloses.js` | 59 |  |
| `components/ContextMenu.jsx` | 256 |  |
| `components/guild/ConfirmDialog.jsx` | 44 |  |
| `hooks/usePointerDrag.js` | 129 |  |
| `utils/imageCrop.js` | 57 |  |
| `components/ImageCropper.jsx` | 194 |  |
| `services/gifService.js` | 30 | `api.js` |
| `components/GifPicker.jsx` | 255 |  |
| `hooks/useSheetDrag.js` | 120 |  |
| `components/EmojiPicker.jsx` | 557 | `emojiUsage.js` |
| `hooks/useLongPress.js` | 69 |  |
| `components/ReactionsDialog.jsx` | 82 |  |
| `components/MessageReactions.jsx` | 248 |  |
| `components/ProfileBanner.jsx` | 25 |  |
| `components/ImportedMessage.jsx` | 99 |  |
| `utils/safetyDialogs.js` | 54 |  |
| `utils/personMenu.js` | 118 |  |
| `components/StatusIcon.jsx` | 18 |  |
| `components/CustomStatus.jsx` | 18 |  |
| `hooks/useVoiceStreams.js` | 10 |  |
| `components/ActivityLine.jsx` | 42 |  |
| `components/voice/UserAvatar.jsx` | 9 |  |
| `components/ErrorState.jsx` | 121 |  |
| `utils/pictureData.js` | 60 |  |
| `components/guild/ChannelIcon.jsx` | 18 |  |
| `utils/userProfile.js` | 17 |  |
| `hooks/useProfileCard.js` | 44 |  |
| `components/Activities.jsx` | 92 |  |
| `components/ProfileCard.jsx` | 65 |  |
| `components/guild/MemberLevel.jsx` | 100 |  |
| `components/guild/MemberCard.jsx` | 159 |  |
| `components/WebhookCard.jsx` | 38 |  |
| `components/ProfilePopover.jsx` | 71 |  |
| `hooks/useAttachmentSrc.js` | 31 | `attachmentCrypto.js`, `attachmentCache.js` |
| `utils/imageLink.js` | 62 |  |
| `utils/imageGallery.js` | 71 | `attachmentCache.js`, `attachmentCrypto.js` |
| `components/MediaCover.jsx` | 25 |  |
| `hooks/useSwipePanes.js` | 443 |  |
| `hooks/useSwipeToReply.js` | 102 |  |
| `hooks/useDoubleTap.js` | 70 |  |
| `components/EmojiSuggestions.jsx` | 48 | `emojiUsage.js` |
| `components/CodeBlock.jsx` | 52 |  |
| `utils/editActions.js` | 162 | `personalDictionary.js` |
| `utils/imageActions.js` | 142 |  |
| `utils/pageMenuTarget.js` | 39 |  |
| `components/SidebarWrapper.jsx` | 13 |  |
| `components/SidebarResizer.jsx` | 73 |  |
| `components/StatusEmojiButton.jsx` | 57 |  |
| `services/profileService.js` | 52 | `api.js` |
| `utils/imageZoom.js` | 65 |  |
| `hooks/useCornerDrag.js` | 94 |  |
| `hooks/useSheetDismiss.js` | 100 |  |
| `components/UserProfile.jsx` | 497 |  |
| `components/UserProfileHost.jsx` | 14 |  |
| `hooks/useFaviconDot.js` | 16 |  |
| `hooks/usePageTitle.js` | 94 |  |
| `components/ConnectionStrip.jsx` | 66 | `ws-client.js`, `api.js` |
| `components/PaneBackButton.jsx` | 20 |  |
| `components/FileDropOverlay.jsx` | 23 |  |
| `hooks/useFileDrop.js` | 74 |  |
| `hooks/useImageLink.js` | 32 |  |
| `hooks/useLocationJump.js` | 20 |  |
| `components/ReportDialog.jsx` | 109 |  |
| `hooks/useFloatingCard.js` | 59 |  |
| `hooks/useSwipeToClose.js` | 96 |  |
| `hooks/useDragReorder.js` | 64 |  |
| `components/ImageMenu.jsx` | 25 |  |
| `hooks/useImageHold.js` | 37 |  |
| `components/UpdateBanner.jsx` | 54 |  |
| `hooks/useDesktopDownloads.js` | 75 |  |
| `components/DownloadsPopup.jsx` | 59 |  |
| `components/OfflineBanner.jsx` | 36 |  |
| `components/Toasts.jsx` | 37 |  |
| `hooks/useImageSrc.js` | 23 |  |
| `components/PageMenus.jsx` | 132 | `personalDictionary.js` |
| `components/SafetyDialogs.jsx` | 99 |  |
| `components/ImageLinkAccount.jsx` | 33 |  |
| `hooks/useInbox.js` | 46 | `api.js`, `pushNotifications.js` |
| `components/Inbox.jsx` | 85 |  |
| `hooks/useDesktopWindow.js` | 36 |  |
| `components/DesktopTitleBar.jsx` | 73 |  |

### Signing up, logging in, gates

| Module | Lines | Uses from the steps |
|---|---:|---|
| `components/RecoveryCodeDisplay.jsx` | 83 |  |
| `components/ServerChoice.jsx` | 90 | `logout.js` |
| `components/Login.jsx` | 404 | `ws-client.js`, `authService.js` |
| `components/PendingApproval.jsx` | 95 | `api.js`, `ws-client.js`, `authService.js` |
| `components/NotificationPrompt.jsx` | 55 |  |
| `components/RecoveryPrompt.jsx` | 34 |  |
| `components/TwoFactorAlert.jsx` | 48 | `authService.js` |
| `components/TermsGate.jsx` | 50 | `api.js` |
| `AuthProvider.jsx` | 109 | `api.js`, `logout.js` |

### Attachments, media and readers

| Module | Lines | Uses from the steps |
|---|---:|---|
| `utils/readerPosition.js` | 8 |  |
| `hooks/useMediaCover.js` | 15 |  |
| `components/VideoControls.jsx` | 208 |  |
| `hooks/useMediaState.js` | 46 |  |
| `voice/popoutWindow.js` | 158 |  |
| `services/videoWindow.js` | 25 |  |
| `components/VideoPlayer.jsx` | 487 | `attachmentCache.js` |
| `components/VoiceMessage.jsx` | 221 |  |
| `components/SiteMediaGate.jsx` | 41 |  |
| `components/Attachment.jsx` | 553 | `attachmentCrypto.js`, `attachmentCache.js`, `videoStream.js`, `attachmentSave.js` |
| `components/YouTubeViewer.jsx` | 64 |  |
| `components/LinkMedia.jsx` | 55 |  |
| `components/RemovableEmbed.jsx` | 26 |  |
| `components/UrlPreviews.jsx` | 131 |  |
| `components/MessageEmbeds.jsx` | 140 |  |
| `components/MessageFiles.jsx` | 126 | `attachmentCrypto.js` |
| `utils/linkCleaner.js` | 23 |  |
| `utils/linkRulesBuiltIn.js` | 32 |  |
| `services/linkRules.js` | 83 | `api.js` |
| `components/FloatingVideo.jsx` | 267 |  |
| `hooks/useDeviceMedia.js` | 103 |  |
| `components/AttachPanel.jsx` | 165 |  |
| `components/AttachmentTray.jsx` | 81 |  |
| `components/VoiceRecorder.jsx` | 206 |  |
| `hooks/useAttachmentDrafts.js` | 232 | `attachmentUpload.js`, `attachmentCrypto.js`, `chunkedAttachment.js` |
| `hooks/useVoiceRecording.js` | 130 |  |
| `components/ImageViewer.jsx` | 510 |  |
| `components/ImageViewerProvider.jsx` | 47 |  |
| `services/epub/sanitize.js` | 208 |  |
| `services/epub/epubBook.js` | 109 |  |
| `utils/epubPosition.js` | 44 |  |
| `components/EpubReader.jsx` | 359 |  |
| `utils/pdfPosition.js` | 57 |  |
| `components/PdfReader.jsx` | 599 |  |
| `components/ReaderProvider.jsx` | 61 |  |

### Messages, the editor and the chat pane

| Module | Lines | Uses from the steps |
|---|---:|---|
| `services/shareService.js` | 84 | `api.js`, `attachmentUpload.js`, `chunkedAttachment.js` |
| `hooks/useGroupPicture.js` | 20 | `groupPictures.js` |
| `components/group/GroupPicture.jsx` | 10 |  |
| `components/guild/InviteEmbed.jsx` | 101 |  |
| `services/interactionService.js` | 72 | `api.js` |
| `components/MessageComponents.jsx` | 212 |  |
| `components/InteractionNotes.jsx` | 69 |  |
| `components/PollVoters.jsx` | 59 |  |
| `components/Poll.jsx` | 340 |  |
| `components/PollEndNotice.jsx` | 78 |  |
| `components/PinNotice.jsx` | 41 |  |
| `utils/callLog.js` | 46 |  |
| `components/CallLogNotice.jsx` | 29 |  |
| `components/guild/ThreadSummary.jsx` | 54 |  |
| `components/guild/JoinLogNotice.jsx` | 40 |  |
| `editor/messageDoc.js` | 269 |  |
| `editor/markdownPreview.js` | 166 |  |
| `editor/editorRegistry.js` | 12 |  |
| `editor/MessageEditor.jsx` | 421 |  |
| `components/MentionSuggestions.jsx` | 94 |  |
| `components/EditorSuggestions.jsx` | 19 |  |
| `hooks/useEditorSuggestions.js` | 124 |  |
| `components/InlineMessageEdit.jsx` | 69 |  |
| `utils/rehypeMentions.js` | 57 |  |
| `utils/rehypeTightLists.js` | 23 |  |
| `components/Timestamp.jsx` | 18 |  |
| `utils/rehypeHighlightShared.js` | 13 |  |
| `utils/messageMenuPlacement.js` | 16 |  |
| `utils/messageGroups.js` | 36 |  |
| `utils/editHistory.js` | 10 |  |
| `components/BlockedMessage.jsx` | 27 |  |
| `components/MessageList.jsx` | 1340 |  |
| `hooks/useChatDestinations.js` | 52 |  |
| `utils/chatDestinations.js` | 16 |  |
| `components/ShareDialog.jsx` | 229 | `attachmentUpload.js`, `chatSend.js` |
| `components/BotModal.jsx` | 144 |  |
| `services/keyboardContent.js` | 47 |  |
| `components/ContactKeyWarning.jsx` | 37 |  |
| `components/SafetyNumberDialog.jsx` | 66 | `keyStore.js`, `contactKeys.js`, `safetyNumber.js` |
| `components/CommandSuggestions.jsx` | 71 |  |
| `hooks/useCommandAutocomplete.js` | 37 |  |
| `components/CommandComposer.jsx` | 229 |  |
| `hooks/useChannelCommands.js` | 57 |  |
| `components/PollDialog.jsx` | 280 |  |
| `components/TimestampDialog.jsx` | 87 |  |
| `utils/forwardPreview.js` | 20 |  |
| `components/Composer.jsx` | 756 | `attachmentCache.js` |
| `components/TypingIndicator.jsx` | 44 |  |
| `components/MessageActionSheet.jsx` | 201 |  |
| `components/MessageMenu.jsx` | 115 |  |
| `components/PinnedMessages.jsx` | 139 |  |
| `components/EditHistoryDialog.jsx` | 77 |  |
| `components/ForwardDialog.jsx` | 80 |  |
| `hooks/useReactions.js` | 167 |  |
| `hooks/useNewDivider.js` | 63 |  |
| `hooks/useUnsentMessages.js` | 109 |  |
| `services/pollService.js` | 32 | `api.js` |
| `components/ChatPane.jsx` | 835 |  |
| `components/SearchDatePicker.jsx` | 68 |  |
| `components/MessageSearch.jsx` | 463 | `searchQuery.js` |
| `components/ChatSearch.jsx` | 38 | `messageSearch.js` |

### Voice and calls

| Module | Lines | Uses from the steps |
|---|---:|---|
| `voice/voiceChain.js` | 79 |  |
| `voice/noise/frames.js` | 41 |  |
| `voice/noise/rnnoise.js` | 71 |  |
| `voice/noise/voiceWorklet.js` | 75 |  |
| `voice/noise/workletPolyfills.js` | 38 |  |
| `voice/noise/deepFilterWorklet.js` | 86 |  |
| `voice/noise/noiseStages.js` | 179 |  |
| `voice/gameCapture.js` | 106 |  |
| `voice/speaking.js` | 134 |  |
| `voice/pushToTalk.js` | 159 |  |
| `voice/rejoin.js` | 45 |  |
| `voice/processStreamSound.js` | 79 |  |
| `voice/voiceClient.js` | 1645 | `ws-client.js` |
| `hooks/useVoice.js` | 9 |  |
| `voice/soundboard.js` | 250 | `api.js`, `ws-client.js` |
| `voice/soundClip.js` | 112 |  |
| `hooks/useCall.js` | 14 | `callClient.js` |
| `hooks/useVoiceMemberDrag.js` | 63 |  |
| `components/guild/VoiceChannelSettings.jsx` | 87 |  |
| `hooks/useVolumeMenu.js` | 63 |  |
| `components/voice/UserVolumeMenu.jsx` | 147 |  |
| `components/voice/VoiceIcons.jsx` | 31 |  |
| `components/guild/VoiceChannelMembers.jsx` | 52 |  |
| `components/voice/VoiceControls.jsx` | 40 |  |
| `components/voice/StreamQualityPicker.jsx` | 67 |  |
| `components/voice/ScreenPicker.jsx` | 168 |  |
| `components/voice/GoLiveDialog.jsx` | 36 |  |
| `components/voice/ScreenShareButton.jsx` | 43 |  |
| `components/voice/CameraButton.jsx` | 41 |  |
| `components/voice/SoundboardPanel.jsx` | 177 |  |
| `components/voice/SoundboardButton.jsx` | 41 |  |
| `components/voice/PushToTalkButton.jsx` | 57 |  |
| `utils/voiceTitle.js` | 20 |  |
| `components/voice/VoiceBar.jsx` | 137 | `callClient.js` |
| `voice/streamWindow.js` | 22 |  |
| `hooks/useStreamWindow.js` | 8 |  |
| `hooks/useStreamOnPage.js` | 30 |  |
| `hooks/useStreamZoom.js` | 178 |  |
| `voice/fullScreen.js` | 18 |  |
| `components/voice/StreamView.jsx` | 401 |  |
| `voice/stage.js` | 17 |  |
| `components/voice/StreamCorner.jsx` | 49 |  |
| `components/voice/StreamPopout.jsx` | 37 |  |
| `voice/youtubeEmbed.js` | 149 |  |
| `voice/watchParty.js` | 301 | `api.js`, `ws-client.js` |
| `hooks/useWatchPartySync.js` | 107 |  |
| `voice/mediaElementPlayer.js` | 156 |  |
| `voice/watchPartyWindow.js` | 27 |  |
| `components/voice/WatchPartyPlayer.jsx` | 402 |  |
| `components/call/IncomingCall.jsx` | 48 | `callClient.js` |
| `utils/overlay.js` | 39 |  |
| `hooks/useGameOverlay.js` | 42 |  |
| `hooks/useNotificationCallActions.js` | 27 | `callClient.js` |
| `components/voice/CameraVideo.jsx` | 37 |  |
| `hooks/useCameraFocus.js` | 46 |  |
| `components/voice/StreamTile.jsx` | 56 |  |
| `components/call/CallStream.jsx` | 57 |  |
| `components/call/CallPanel.jsx` | 124 | `callClient.js` |
| `components/group/GroupCallPanel.jsx` | 109 | `callClient.js` |
| `voice/tileFit.js` | 15 |  |
| `hooks/useFittedTiles.js` | 25 |  |
| `components/voice/WatchPartyActivity.jsx` | 52 |  |
| `components/voice/WatchPartySearchResults.jsx` | 68 |  |
| `components/voice/WatchPartyMediaResults.jsx` | 83 |  |
| `components/voice/WatchPartyPanel.jsx` | 294 |  |
| `components/guild/VoiceChannelView.jsx` | 306 |  |
| `voice/micTest.js` | 85 |  |

### Direct messages, notes, groups, bots' DMs, friends

| Module | Lines | Uses from the steps |
|---|---:|---|
| `services/botDmService.js` | 19 | `api.js` |
| `components/DmMenu.jsx` | 102 | `callClient.js` |
| `components/group/UserPicker.jsx` | 49 |  |
| `components/group/NewGroupDialog.jsx` | 66 | `groupKeys.js`, `groupCrypto.js` |
| `components/DmSidebar.jsx` | 233 |  |
| `hooks/useAdminAlerts.js` | 51 | `api.js`, `ws-client.js` |
| `hooks/useBotDmList.js` | 84 | `ws-client.js` |
| `hooks/useConversationSettings.js` | 70 | `ws-client.js` |
| `hooks/usePreferencesSync.js` | 30 | `api.js`, `ws-client.js` |
| `hooks/useBlocksSync.js` | 29 | `api.js`, `ws-client.js` |
| `hooks/useFriendsSync.js` | 25 | `ws-client.js` |
| `components/Friends.jsx` | 268 |  |
| `components/group/GroupMembers.jsx` | 286 | `groupKeys.js`, `groupCrypto.js` |
| `components/group/GroupDm.jsx` | 201 | `useGroupConversation.js`, `groupKeys.js`, `callClient.js` |
| `hooks/useBotDm.js` | 213 | `ws-client.js` |
| `components/BotDm.jsx` | 107 |  |
| `hooks/useIsAdmin.js` | 18 | `api.js` |

### Guilds: events, lists, documents

| Module | Lines | Uses from the steps |
|---|---:|---|
| `components/events/EventEmoji.jsx` | 9 |  |
| `hooks/useGuildEvents.js` | 120 | `ws-client.js` |
| `hooks/useEventHistory.js` | 76 | `ws-client.js` |
| `components/documents/DocumentCover.jsx` | 46 |  |
| `components/events/EventCard.jsx` | 54 |  |
| `components/events/EventCalendar.jsx` | 199 |  |
| `components/events/EventWeek.jsx` | 192 |  |
| `components/events/RsvpButton.jsx` | 76 |  |
| `components/events/ScopeDialog.jsx` | 57 |  |
| `components/events/EventEmbed.jsx` | 119 | `ws-client.js` |
| `components/events/EventsDialog.jsx` | 560 |  |
| `components/events/EventEditor.jsx` | 575 | `attachmentUpload.js`, `attachmentCache.js` |
| `utils/taskTree.js` | 204 |  |
| `utils/taskLabels.js` | 37 |  |
| `components/guild/TaskBits.jsx` | 95 |  |
| `components/guild/TaskLabelPicker.jsx` | 247 |  |
| `components/guild/TaskDetail.jsx` | 619 | `ws-client.js` |
| `components/guild/TaskLabelFilter.jsx` | 80 |  |
| `hooks/useTaskBoard.js` | 196 | `ws-client.js` |
| `components/guild/ListChannelView.jsx` | 424 |  |
| `hooks/useDocuments.js` | 166 | `ws-client.js` |
| `documents/documentText.js` | 33 |  |
| `documents/documentSchema.js` | 153 |  |
| `documents/documentSerializer.js` | 80 |  |
| `documents/documentMarkdown.js` | 123 |  |
| `documents/editorSetup.js` | 404 | `attachmentCrypto.js`, `attachmentCache.js` |
| `documents/collabCursors.js` | 74 |  |
| `documents/documentCollab.js` | 401 | `ws-client.js` |
| `components/documents/DocumentEditor.jsx` | 575 | `attachmentUpload.js`, `attachmentCache.js` |
| `components/documents/DocChannelView.jsx` | 424 |  |

### Guilds: text channels, members, roles, settings

| Module | Lines | Uses from the steps |
|---|---:|---|
| `components/guild/AddGuildDialog.jsx` | 83 |  |
| `components/guild/GuildMenu.jsx` | 122 |  |
| `utils/guildFolders.js` | 163 |  |
| `components/guild/FolderMenu.jsx` | 44 |  |
| `components/guild/FolderSettingsDialog.jsx` | 78 |  |
| `components/guild/InviteDialog.jsx` | 112 |  |
| `utils/auditLog.js` | 260 |  |
| `components/guild/AuditLogDialog.jsx` | 175 |  |
| `components/guild/LeaderboardDialog.jsx` | 63 |  |
| `hooks/useRailDrag.js` | 94 |  |
| `components/guild/RolesSettings.jsx` | 265 |  |
| `components/guild/EmojiSettings.jsx` | 155 |  |
| `components/guild/SoundboardSettings.jsx` | 232 |  |
| `components/guild/LevelSettings.jsx` | 179 |  |
| `components/guild/MediaServerSettings.jsx` | 156 |  |
| `services/historyImport/archive.js` | 38 |  |
| `services/historyImport/discordChatExporter.js` | 277 |  |
| `services/historyImport/runImport.js` | 255 |  |
| `components/guild/GuildImport.jsx` | 633 |  |
| `components/guild/GuildSettingsDialog.jsx` | 466 |  |
| `components/Sidebar.jsx` | 299 |  |
| `hooks/useChannelDrag.js` | 182 |  |
| `components/guild/ChannelPermissions.jsx` | 214 |  |
| `components/guild/ChannelWebhooks.jsx` | 233 |  |
| `components/guild/PrivateChoice.jsx` | 36 |  |
| `components/guild/ChannelDialog.jsx` | 239 |  |
| `components/guild/CategoryDialog.jsx` | 119 |  |
| `components/guild/NotificationDialog.jsx` | 54 |  |
| `components/guild/ChannelMenu.jsx` | 133 |  |
| `components/guild/CategoryMenu.jsx` | 90 |  |
| `components/guild/CloneChannelDialog.jsx` | 60 |  |
| `components/guild/GuildSidebar.jsx` | 699 |  |
| `hooks/useGuildList.js` | 502 | `ws-client.js` |
| `components/guild/MemberList.jsx` | 115 |  |
| `components/guild/VoiceChatPane.jsx` | 57 |  |
| `hooks/useChannel.js` | 461 | `ws-client.js` |
| `components/guild/GuildSearch.jsx` | 54 |  |
| `components/guild/ChannelMuteMenu.jsx` | 94 |  |
| `components/guild/ThreadDialog.jsx` | 81 |  |
| `components/guild/ThreadPane.jsx` | 269 | `ws-client.js` |
| `components/guild/ThreadList.jsx` | 127 | `ws-client.js` |
| `components/guild/NsfwAgeGate.jsx` | 46 |  |
| `components/guild/GuildView.jsx` | 614 | `ws-client.js` |
| `components/guild/InvitePage.jsx` | 79 |  |

### Settings, admin, developer pages

| Module | Lines | Uses from the steps |
|---|---:|---|
| `hooks/useDesktopApp.js` | 126 | `ws-client.js`, `pushNotifications.js`, `callClient.js` |
| `hooks/useAndroidApp.js` | 94 | `callClient.js` |
| `services/developerService.js` | 60 | `api.js` |
| `components/developers/DeveloperPage.jsx` | 37 |  |
| `components/developers/PermissionChecklist.jsx` | 44 |  |
| `components/developers/AuthorizePage.jsx` | 271 |  |
| `components/NotificationSettings.jsx` | 109 |  |
| `components/ReactionNotificationSettings.jsx` | 41 |  |
| `components/AppUpdateSettings.jsx` | 78 |  |
| `components/AccountSecuritySettings.jsx` | 135 | `authService.js` |
| `components/TwoFactorSettings.jsx` | 256 | `authService.js` |
| `components/DeleteAccountSettings.jsx` | 104 | `authService.js` |
| `utils/deviceName.js` | 40 |  |
| `components/DeviceSettings.jsx` | 102 | `api.js` |
| `components/VoiceRegionsAdmin.jsx` | 214 | `api.js` |
| `components/StorageAdmin.jsx` | 118 | `api.js` |
| `components/AdminSettings.jsx` | 657 | `api.js`, `ws-client.js` |
| `components/DateTimeSettings.jsx` | 35 |  |
| `components/SpellcheckSettings.jsx` | 53 | `personalDictionary.js` |
| `components/PrivacySettings.jsx` | 134 |  |
| `components/StorageSettings.jsx` | 134 | `offlineCopy.js`, `searchIndex.js` |
| `components/BlockedUsers.jsx` | 51 |  |
| `components/AuthorisedApps.jsx` | 60 |  |
| `components/AdminReports.jsx` | 175 | `ws-client.js` |
| `components/ProfileVisibilitySettings.jsx` | 35 |  |
| `components/ImportedMessagesSettings.jsx` | 86 |  |
| `components/ContentSettings.jsx` | 43 |  |
| `components/ThemeSettings.jsx` | 110 |  |
| `components/MessageDisplaySettings.jsx` | 32 |  |
| `components/MessageDoubleClickSettings.jsx` | 45 |  |
| `components/PipSettings.jsx` | 31 |  |
| `components/LanguageSettings.jsx` | 23 |  |
| `components/SoundSettings.jsx` | 59 |  |
| `components/CameraSettings.jsx` | 93 |  |
| `components/VoiceSettings.jsx` | 437 |  |
| `components/DesktopAppSettings.jsx` | 141 |  |
| `components/AndroidAppSettings.jsx` | 79 |  |
| `components/Settings.jsx` | 471 |  |
| `components/developers/CopyField.jsx` | 42 |  |
| `components/developers/ApplicationPage.jsx` | 493 |  |
| `components/developers/DeveloperPortal.jsx` | 128 |  |

### The app around it all

| Module | Lines | Uses from the steps |
|---|---:|---|
| `components/UserMenu.jsx` | 187 |  |
| `components/UserPanel.jsx` | 77 | `ws-client.js` |
| `components/Layout.jsx` | 459 | `callClient.js`, `ws-client.js`, `api.js`, `useGroupList.js` |
| `App.jsx` | 265 | `Dm.jsx`, `Notes.jsx`, `api.js`, `ws-client.js`, `logout.js` |
| `main.jsx` | 63 |  |
| `overlay/Overlay.jsx` | 191 |  |
| `overlay/main.jsx` | 10 |  |
