//! Keys that a quantum computer couldn't open either (`docs/post-quantum.md`). Today's app doesn't use them yet.
//!
//! A key's wrapped with both P-256 and ML-KEM-768: whoever opens it has to break both. That only holds if the
//! secrets here are random, never made from a P-256 key, and never sent with only P-256 around them.

use data_encoding::BASE64URL_NOPAD;
use sha2::{Digest, Sha256};
use voicaw_core::post_quantum::{
    KEM_CIPHERTEXT_BYTES, dsa_public_key, kem_decapsulate, kem_encapsulate, kem_public_key,
};
use zeroize::Zeroizing;

use super::account::{Backup, EncryptionKey, IdentityKey, public_point, verify};
use super::json::Fields;
use super::key::Key;
use super::own::OwnPurpose;
use super::{Refused, Result, decode, decode_exact, encode, random};

const KEYS_PURPOSE: &str = "voicaw/pq-keys/v1";
const HASH_PURPOSE: &str = "voicaw/kem-key-hash/v1";
const WRAP_PURPOSE: &str = "voicaw/hybrid-wrap/v1";
const KEM_KEY: usize = 1184;
/// The ciphertext, a nonce, the key and its tag.
const WRAPPED: usize = KEM_CIPHERTEXT_BYTES + 12 + 32 + 16;

/// An account's: seeds, which its keys are made of.
#[derive(Clone)]
pub struct PostQuantumSecrets {
    kem: Zeroizing<[u8; 64]>,
    /// What only its owner reads is encrypted with keys made of it.
    own: Zeroizing<[u8; 32]>,
    /// For signing, one day.
    signing: Zeroizing<[u8; 32]>,
}

/// What's published of them, as text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PostQuantumPublic {
    pub kem: String,
    pub signing_hash: String,
}

impl PostQuantumPublic {
    fn signed(&self) -> Vec<u8> {
        format!("{}\n{}", self.kem, self.signing_hash).into_bytes()
    }

    pub fn sign(&self, me: &IdentityKey) -> String {
        encode(&me.sign(KEYS_PURPOSE, &self.signed()))
    }

    /// Whether they're really this identity key's.
    pub fn verify(&self, identity: &str, signature: &str) -> bool {
        decode_exact::<KEM_KEY>(&self.kem).is_ok()
            && decode_exact::<32>(&self.signing_hash).is_ok()
            && decode(signature).is_ok_and(|it| verify(identity, KEYS_PURPOSE, &self.signed(), &it))
    }
}

/// A few letters that stand for an ML-KEM key.
pub fn kem_key_hash(kem: &str) -> Result<String> {
    let key = decode_exact::<KEM_KEY>(kem)?;
    let hash =
        Sha256::new_with_prefix(HASH_PURPOSE).chain_update("\n").chain_update(key).finalize();
    Ok(BASE64URL_NOPAD.encode(&hash[..16]))
}

impl PostQuantumSecrets {
    pub fn new() -> Self {
        let (kem, own, signing) = (random(), random(), random());
        Self {
            kem: Zeroizing::new(kem),
            own: Zeroizing::new(own),
            signing: Zeroizing::new(signing),
        }
    }

    /// None if the account has none yet. Refused if they're there but can't be used, so that nobody takes it for
    /// an account without.
    pub fn of(keys: &Backup) -> Result<Option<Self>> {
        let all = keys.read()?;
        let Some(secrets) = all.get("private").ok_or(Refused)?.get("pq") else { return Ok(None) };
        if secrets.whole("v")? != 1 {
            return Err(Refused);
        }
        Ok(Some(Self {
            kem: Zeroizing::new(decode_exact(secrets.text("kemSeed")?)?),
            own: Zeroizing::new(decode_exact(secrets.text("selfSecret")?)?),
            signing: Zeroizing::new(decode_exact(secrets.text("sigSeed")?)?),
        }))
    }

    pub fn public(&self) -> Result<PostQuantumPublic> {
        let kem = kem_public_key(&*self.kem).ok_or(Refused)?;
        let signing = dsa_public_key(&*self.signing).ok_or(Refused)?;
        Ok(PostQuantumPublic { kem: encode(&kem), signing_hash: encode(&Sha256::digest(signing)) })
    }

    /// What's encrypted for oneself opens with it.
    pub fn own_key(&self, purpose: OwnPurpose) -> Key {
        Key::derived(&*self.own, purpose.second_version())
    }
}

impl Default for PostQuantumSecrets {
    fn default() -> Self {
        Self::new()
    }
}

/// Which copy of which key of a conversation: the two people, the key's number, who made it and whose copy it is.
pub fn epoch_context(people: (i64, i64), epoch: i64, by: i64, to: i64) -> String {
    let (low, high) = (people.0.min(people.1), people.0.max(people.1));
    format!("voicaw/dm-epoch-key/v1|{low}|{high}|{epoch}|{by}|{to}")
}

/// Wraps keys for somebody, or opens those they wrapped for us.
pub struct Wrapping<'a> {
    pub mine: &'a EncryptionKey,
    /// The other's encryption key, checked.
    pub theirs: &'a str,
    /// What the key's for: [`epoch_context`], or a group's.
    pub context: &'a str,
}

impl Wrapping<'_> {
    /// From both secrets, and everything both sides used.
    fn key(
        &self,
        kem_secret: &[u8],
        by: &str,
        to: &str,
        kem: &[u8],
        ciphertext: &[u8],
    ) -> Result<Key> {
        let transcript = Sha256::new()
            .chain_update(public_point(by)?)
            .chain_update(public_point(to)?)
            .chain_update(kem)
            .chain_update(ciphertext)
            .finalize();
        let purpose = format!("{WRAP_PURPOSE}\n{}\n{}", self.context, encode(&transcript));
        let shared = self.mine.secret_with(self.theirs)?;
        let mut secret = Zeroizing::new([0; 64]);
        secret[..32].copy_from_slice(kem_secret.get(..32).ok_or(Refused)?);
        secret[32..].copy_from_slice(&*shared);
        Ok(Key::derived(&*secret, &purpose))
    }

    /// `kem`: their ML-KEM key, checked.
    pub fn wrap(&self, key: &[u8; 32], kem: &str) -> Result<String> {
        let kem = decode_exact::<KEM_KEY>(kem)?;
        let made = kem_encapsulate(&kem, &Zeroizing::new(random())).ok_or(Refused)?;
        let (ciphertext, secret) = made.split_at(KEM_CIPHERTEXT_BYTES);
        let wrapping = self.key(secret, &self.mine.public(), self.theirs, &kem, ciphertext)?;
        let wrapped = [ciphertext, &wrapping.seal(self.context, key)].concat();
        Ok(format!("v2.{}", encode(&wrapped)))
    }

    pub fn open(&self, mine: &PostQuantumSecrets, envelope: &str) -> Result<Zeroizing<[u8; 32]>> {
        let wrapped = decode_exact::<WRAPPED>(envelope.strip_prefix("v2.").ok_or(Refused)?)?;
        let (ciphertext, sealed) = wrapped.split_at(KEM_CIPHERTEXT_BYTES);
        // One that's been changed gives another secret, which then opens nothing.
        let secret = kem_decapsulate(&*mine.kem, ciphertext).ok_or(Refused)?;
        let kem = kem_public_key(&*mine.kem).ok_or(Refused)?;
        let wrapping = self.key(&secret, self.theirs, &self.mine.public(), &kem, ciphertext)?;
        let key = Zeroizing::new(wrapping.open(self.context, sealed.to_vec())?);
        key.as_slice().try_into().map(Zeroizing::new).map_err(|_| Refused)
    }
}
