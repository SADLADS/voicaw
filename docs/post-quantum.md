# Post-quantum encryption (plan, being built)

Status, 2026-12-23: step 1 (the crypto module) is built and nothing uses it yet; the rest is a
plan. It replaces the design of 2026-12-03 (branch `post-quantum-design`), keeping most of it; What changed says what and why. The user's
decisions (2026-12-23) are at the end and in `docs/decisions.md`.

## Summary

Yes, it's possible, without new accounts, "key changed" warnings or losing any history.

- **Now:** a hybrid of today's P-256 and **ML-KEM-768** (FIPS 203) for DMs, group DMs and calls.
  An attacker has to break both, so it's never weaker than today.
- **Notes, dictionary, emoji usage:** a random symmetric key, no public-key encryption at all.
- **Later:** post-quantum signatures. Forging one needs a quantum computer at the time, so
  nothing recorded today is at risk from waiting.
- **What people notice:** typing their password once on each logged-in device, and saving one new
  recovery code. Until they do, everything works as it does now.
- **Old messages** move to the new format afterwards, so support for the old one can be removed.
  That can't protect copies someone has already taken.

## What's exposed

The threat is "harvest now, decrypt later": copy ciphertext today, open it once a quantum computer
can break elliptic curves. The server is untrusted, so assume the attacker has the database: every
public key and every envelope.

| What | Protected by | Exposed later? |
|---|---|---|
| DMs, reactions, link previews, DM call keys | one fixed ECDH key per pair | **Yes, the whole history** |
| Group messages, names, pictures, calls | epoch keys wrapped with ECDH | **Yes** |
| Notes, dictionary, emoji usage | ECDH with your own key | **Yes**, from your public key alone |
| Attachments | a random key inside the message | Yes, through the message |
| Recovery backup | the 125-bit code, symmetric | No |
| Key backup | OPAQUE `exportKey` | Only by guessing the password (see Not covered) |
| Connections to Voicaw's sites | TLS | **Already post-quantum** (below) |
| Guild voice, on the network | WebRTC's DTLS | Yes; guilds aren't end-to-end encrypted |

AES-256, SHA-2, HKDF and argon2id are fine as they are.

**TLS is done.** Checked 2026-12-23: app, api, media, updates, rtc and voicaw.com all negotiate
`X25519MLKEM768` with a client that offers it, so someone recording the network already gets
nothing from an up-to-date browser. What's left is the server itself and copies of its database.

## What changed from the December design

1. **The new keys must be random, not derived from the identity key.** That design derived the
   ML-KEM seed and the notes secret from the identity *private* key, to avoid new recovery codes.
   But the identity *public* key is published, and a quantum computer gets the private key from
   it. The rest of the PKCS#8 bytes are constant (checked: rebuilt exactly, 200 of 200), so the
   attacker derives the ML-KEM key too, and nothing is protected. Nothing post-quantum may be
   derived from, or wrapped only with, a P-256 key.
2. **So a new recovery code is needed**, since a device can't add keys to the recovery backup
   without the code.
3. **Writing turns on per account, once its devices are ready**, not for everyone on a date.
4. **Old apps can't silently move a chat back** (No going back).
5. The post-quantum signing key is made now, unused, so nobody has to do this twice.
6. nginx needs no change.

## Design

### Keys

Three random secrets per account, made on the device:

- `kemSeed` (64 bytes): the ML-KEM-768 key pair.
- `selfSecret` (32 bytes): notes, dictionary, emoji usage.
- `sigSeed` (32 bytes): an ML-DSA-65 key pair, for later.

They go inside `private` in both backups (as `private.pq`), still `{v:1}`. Today's apps re-encrypt `private` whole
when a password changes, so an old app doesn't drop them. Only seeds are stored (public keys are
recomputed), which keeps a backup well under the server's 4096-character limit.

**Published:** the ML-KEM public key (1184 bytes) and the SHA-256 of the ML-DSA one, signed
together by the identity key (`voicaw/pq-keys/v1`). Identity keys don't change, so there are no
warnings and safety numbers stay the same. Contacts fetch the keys once and pin them
(`contactKeys.js`); `/dms-list` carries only a hash. Each device checks the server publishes its
own keys unaltered.

**Withheld keys:** the server could pretend someone hasn't upgraded. Each DM's encrypted header
therefore gains a short hash of the sender's ML-KEM key (there's room in its 160 bytes, and
today's apps ignore extra fields), so a contact who sees the hash but no key is warned.

### Library

RustCrypto's `ml-kem` and `ml-dsa` crates, in the Rust core (`client/core/src/post_quantum.rs`; until
2026-12-23 it was `@noble/post-quantum`), behind one small module so they can be swapped. WebCrypto's ML-KEM isn't
usable yet: absent in the Chrome 153 our browser checks use, behind a preference in Firefox 157,
and no sign of it found for Safari.

- **Speed is no issue:** about 0.1 ms per operation on polaris (0.3 ms with the JavaScript). A phone will
  be slower, but it's once per key, not per message.
- **Not independently audited**, as the JavaScript library wasn't. The crates are written to be
  constant-time, which JavaScript can't be, though a browser's WebAssembly compiler doesn't promise to
  keep that. The hybrid is the safety net: if it fails, chats are as safe as today. The exact versions
  are pinned (`Cargo.toml`). Read the changes and RUSTSEC's advisories before moving them.
- **Only ML-KEM and ML-DSA are in Rust.** The P-256 and AES keys stay WebCrypto's: Rust would need the
  raw keys, which today no script can read.
- **The seed is readable by page scripts**, unlike today's non-extractable keys. On its own it
  opens nothing, since the P-256 half stays non-extractable. Move to WebCrypto when it's there.

### DMs: key epochs

ML-KEM can't give two people a shared key without sending something, so the fixed DM key becomes an
epoch key, as groups have:

1. Whoever sends first makes 32 random bytes and wraps them for both people (themselves too, for
   their other devices).
2. The wrapping key is `HKDF(ML-KEM secret || ECDH secret)`, bound to both people, the epoch,
   the public keys and the ML-KEM ciphertext. Keeping ECDH in it also proves who made the epoch,
   which ML-KEM alone doesn't, and keeps DMs deniable (no signature).
3. `dm_epochs` and `dm_epoch_keys` hold the result: about 3 KB per chat, not per message. Two
   people making one at once: one gets 409 and uses the other's.

Messages are `v3.<epoch>.<base64>`, with the epoch in the additional data. Reactions, link previews
and call keys use the epoch of their message or call, and attachments follow from the message.
Old `v1.` and `v2.` messages are read with the old key until they've been moved (Old messages).

A new epoch is made when either person's keys change. This isn't forward secrecy: someone who gets
your private keys can still read the history, as today.

### Groups

Only the wrap changes: `v2.` envelopes from `wrapGroupKey`, with the same combination as DMs. The
messages inside don't change. Both sides already allow a new epoch without a membership change, so
once every member is ready the next sender makes a hybrid one. A group is only as protected as its
least-upgraded member: adding someone who isn't ready takes new messages back to today's
protection until they are, and the members panel says so.

### Notes, dictionary, emoji usage

Keys come from `selfSecret` with HKDF. The dictionary and emoji usage move at their next save. New
notes use the new key; the old ones move with Old messages.

### Notifications

A push carries the epoch number, not the ML-KEM data (too big beside the message in 4 KB). A device
that hasn't opened that epoch yet shows "New message"; the app fetches new epochs whenever it's open.

## Moving people over

This is the risky part: people are using the app, on several devices and versions. The rules:
**nobody loses a message, nobody is logged out, and a chat only changes once everyone in it can
read the result.**

**Why a password.** A logged-in device can't open the key backup, and passing the new keys between
devices under the old ones would hand them to the attacker this is meant to stop.

**First device:**
1. Logging in does it as part of the login. Devices already logged in show a banner that can be
   dismissed: "Upgrade your encryption", which asks for the password.
2. It shows a new recovery code. Nothing is saved until the person says they've kept it.
3. Both backups, the new code and the public keys are saved in one transaction, against the backup
   it started from (409 if another device got there first, which then just loads those keys).

**Other devices:** the same banner asks for the password only and opens the new backup. A login
always loads the keys.

**Ready:** each device reports that it has the keys (a column on `sessions`). An account is ready
when every session used in the last 30 days has them. Logins last 30 days without use, so forgotten
devices drop out on their own. An account can also switch at once from Settings → Privacy.

| Situation | What happens |
|---|---|
| Contact hasn't upgraded | The chat stays as it is; nothing breaks |
| Both ready | The next message makes the epoch, and the chat moves by itself |
| A device without the keys, in a moved chat | Old messages show; new ones say "Enter your password to read this" |
| An old app, in a moved chat | Can't read new messages; sending says "Please update the app" |
| Password change or recovery in an old app | The keys are kept |
| Someone loses the new recovery code | As today: make another in Settings with the password |

**No going back.** Once a chat has a hybrid epoch, apps refuse to send in it the old way, and the
server refuses old envelopes for it, and old group wraps while all members are ready. Otherwise an
out-of-date app or a dishonest server could undo it.

## Old messages

Decided 2026-12-23: old messages stay as they are at first and move later, so that the old formats
can be dropped once everyone on live has switched. This also takes the old ciphertext out of the
live database, so a *later* leak doesn't expose it. It does nothing about copies already taken.

**Who converts:** your own app re-encrypts what *you* wrote (messages, reactions, link previews,
earlier versions in the edit history), slowly, in the background, once the chat has moved. An author can
already edit their messages, so this gives nobody a new power. Letting either person convert the
whole chat would be quicker, but then a contact could rewrite your words.

**How:**
- A route of its own takes a batch of the caller's rows and replaces only old envelopes with new
  ones, once each, and only if the row hasn't changed since it was read. It isn't an edit: no
  "edited" mark, notification, unread count or edit-history entry.
- The device opens the new envelope again and compares it with the original before sending it. It
  can stop and carry on at any time. A row that won't decrypt is left alone and counted.
- The message header is marked as converted, with the row's original time. Messages from before headers
  gain no proof they never had: the mark only says what the author's device was shown.
- **Groups:** message keys there are random, so each member first replaces their own old key wraps
  with hybrid ones. Messages in the oldest formats are then converted (and signed) by their authors.
- Back up the database first. The nightly backup keeps one copy, but the machine's daily, weekly
  and monthly backups hold the old ciphertext until they expire.

**People who never come back:** for a deleted account, the other person's app converts the messages,
as they're the only reader left. For an account that's merely away, the old code waits. The admin page
counts what's left (accounts not upgraded, old rows by kind; numbers only), which is what "everyone
has switched" is judged by.

**Removing the old code**, once the count is zero or you decide what's left can be given up:
1. Stop accepting old formats from apps, and require the upgrade at login.
2. A release later, remove reading `v1.`/`v2.` messages, old group wraps, and the old notes,
   dictionary and emoji keys, with the converter last. **This can't be undone:** any row still in an old
   format becomes unreadable, so it needs its own go-ahead with the numbers in front of you.

P-256 itself stays, as the other half of the hybrid, and for identity keys. That isn't leftover support.

## Steps

Each step is its own branch and release, and the app is fully usable between them.

1. **Preparation** (built 2026-12-23, `client/src/services/postQuantum.js`): the account's secrets,
   publishing and checking them, keys from `selfSecret`, and the hybrid wrap DMs and groups will
   share. The app doesn't import it yet, so nothing changes for anyone. Tested against NIST's
   vectors (`src/test/nistVectors.json`), a second implementation on Node's own ML-KEM, and a fixed
   envelope every later version must open (`src/test/hybridWrapVector.json`). ML-KEM and ML-DSA
   moved to the Rust core the same day, with the same results.
2. **Reading.** Web, desktop and Android learn every new format; the server accepts longer wraps
   (200 characters at most now) and gets the tables. Nothing writes them yet. Wait until nearly all
   active sessions are on this version or later.
3. **Keys.** The upgrade banner, new recovery codes, publishing, pinning, readiness. New accounts
   get everything at sign-up. Notes, dictionary and emoji usage move, once the account is ready.
   Start with your own account, then a few friends, then everyone.
4. **DMs and calls** write epochs, behind an admin setting, for pairs who are both ready.
5. **Groups** write hybrid wraps, behind the same setting.
6. **Finish.** Settings → Privacy shows whether your account, and each chat, is upgraded. Update the
   privacy policy, the docs and all four languages (each step does its own part too).
7. **Old messages.** Convert them once steps 4 and 5 have settled, your own chats first.
8. **Remove the old formats**, when the counts allow it and you say so.
9. **Later: signatures.** ML-DSA-65 beside ECDSA for the membership log, group messages and names
   (3309 bytes each instead of 64, so it needs a design of its own), then a new safety number, and
   desktop update signatures.

**If something goes wrong:** the setting stops new chats from moving. Chats already moved stay
moved and readable, so from step 4 on, the reading code can't be rolled back. That's why step 2
ships alone, and why step 4 starts small. Back up the database before steps 3 and 4.

**Tests that matter most:** an upgraded and an un-upgraded account talking; one account with one
device of each kind; an old app changing the password and using a recovery code after the upgrade;
two devices upgrading at once; two people making an epoch at once; a server that withholds keys,
swaps them or replays an old epoch; calls and pushes on a device without the epoch. e2e runs the
last release's client against the new server.

## Not covered

- **Copies already taken** of messages sent before the switch. Converting them can't reach those.
- **OPAQUE** (login). No post-quantum version is ready: the IETF work (`draft-vos-cfrg-pqpake`) is
  a different protocol and still a draft. The server's operator can already try to guess passwords
  against its own records; a quantum computer could let others who recorded a login do so too. A
  strong password is the protection either way.
- **Guild voice** on the network: waits for browsers and LiveKit. DM and group calls don't
  depend on it, since their media is encrypted with the call key.
- **The web app's code**, delivered by the server, stays the gap it was.

## Decisions (the user, 2026-12-23)

1. Everyone who upgrades gets a **new recovery code**; the old one stops working once it's saved.
2. The banner is **dismissible** and comes back weekly.
3. An account switches once **all its devices** used in the last 30 days are ready.
4. **A library now**, not waiting for WebCrypto: `@noble/post-quantum`, then the Rust core's crates.
5. Old messages are **left for now and converted later**, to drop support for the old formats once
   everyone on live has switched.

Still open, for step 8: what to do about accounts that never come back.

## Sources

Checked 2026-12-23. Local checks: TLS with `openssl s_client`, WebCrypto in the Playwright Chrome,
library speed and sizes in Node 24, the PKCS#8 rebuild.

- Library audit status: the READMEs of `@noble/post-quantum` 0.8.1 and `ml-kem` 0.3.8, and RUSTSEC
  (one advisory for `ml-dsa`, fixed before the version used; none for `ml-kem`)
- [Firefox 157 release notes](https://developer.mozilla.org/en-US/docs/Mozilla/Firefox/Releases/157)
- [Hybrid PQ-PAKE draft](https://datatracker.ietf.org/doc/draft-vos-cfrg-pqpake/)
- [NIST IR 8547](https://nvlpubs.nist.gov/nistpubs/ir/2026/NIST.IR.8547.pdf): elliptic curves
  deprecated after 2030, disallowed after 2035 (from summaries of it, not read in full)
