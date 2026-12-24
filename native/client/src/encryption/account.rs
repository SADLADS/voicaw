//! An account's own keys, and the safety number of two.

use p256::ecdsa::signature::{Signer, Verifier};
use p256::ecdsa::{Signature, SigningKey, VerifyingKey};
use p256::elliptic_curve::Generate;
use p256::elliptic_curve::sec1::ToSec1Point;
use p256::pkcs8::{DecodePrivateKey, EncodePrivateKey};
use p256::{PublicKey, SecretKey, ecdh};
use sha2::{Digest, Sha512};
use zeroize::Zeroizing;

use super::json::{Fields, Value, parse, quoted};
use super::key::Key;
use super::{Refused, Result, decode, encode};

const KEY_PURPOSE: &str = "voicaw/encryption-key/v1";
const BACKUP_PURPOSE: &str = "voicaw/key-backup/v1";

/// Who somebody is: it signs, and safety numbers are made of it.
#[derive(Clone)]
pub struct IdentityKey(SigningKey);

/// What conversations' keys are made with.
#[derive(Clone)]
pub struct EncryptionKey(SecretKey);

/// What's published of them, as text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicKeys {
    pub identity: String,
    pub encryption: String,
    /// The identity key's, on the encryption key.
    pub signature: String,
}

/// A signature on `text` for this purpose.
fn signed(purpose: &str, text: &[u8]) -> Vec<u8> {
    [purpose.as_bytes(), b"\n", text].concat()
}

/// Whether the owner of this identity key signed it. Not if the key's no key.
pub(super) fn verify(identity: &str, purpose: &str, text: &[u8], signature: &[u8]) -> bool {
    let checked = || {
        let key = VerifyingKey::from_sec1_bytes(&public_point(identity)?).map_err(|_| Refused)?;
        let signature = Signature::from_slice(signature).map_err(|_| Refused)?;
        key.verify(&signed(purpose, text), &signature).map_err(|_| Refused)
    };
    checked().is_ok()
}

/// Whether this encryption key is really its identity key's.
pub fn verify_encryption_key(keys: &PublicKeys) -> bool {
    let signature = decode(&keys.signature);
    signature.is_ok_and(|signature| {
        verify(&keys.identity, KEY_PURPOSE, keys.encryption.as_bytes(), &signature)
    })
}

/// A public key as it's published: an uncompressed point.
pub(super) const POINT: usize = 65;

pub(super) fn public_point(text: &str) -> Result<[u8; POINT]> {
    super::decode_exact(text)
}

impl IdentityKey {
    fn from_text(text: &str) -> Result<Self> {
        let der = Zeroizing::new(decode(text)?);
        SigningKey::from_pkcs8_der(&der).map(Self).map_err(|_| Refused)
    }

    pub fn public(&self) -> String {
        encode(self.0.verifying_key().to_sec1_point(false).as_bytes())
    }

    /// 64 bytes: r, then s.
    pub(super) fn sign(&self, purpose: &str, text: &[u8]) -> [u8; 64] {
        let signature: Signature = self.0.sign(&signed(purpose, text));
        signature.to_bytes().into()
    }
}

impl EncryptionKey {
    pub(super) fn from_text(text: &str) -> Result<Self> {
        let der = Zeroizing::new(decode(text)?);
        SecretKey::from_pkcs8_der(&der).map(Self).map_err(|_| Refused)
    }

    pub fn public(&self) -> String {
        encode(self.0.public_key().to_sec1_point(false).as_bytes())
    }

    /// What only the two of them can work out. `theirs`: a key that's been checked.
    pub(super) fn secret_with(&self, theirs: &str) -> Result<Zeroizing<[u8; 32]>> {
        let theirs = PublicKey::from_sec1_bytes(&public_point(theirs)?).map_err(|_| Refused)?;
        let secret = ecdh::diffie_hellman(self.0.to_nonzero_scalar(), theirs.as_affine());
        let mut bytes = Zeroizing::new([0; 32]);
        bytes.copy_from_slice(secret.raw_secret_bytes());
        Ok(bytes)
    }

    /// The key for `purpose` that only the two of them can make.
    pub(super) fn key_with(&self, theirs: &str, purpose: &str) -> Result<Key> {
        Ok(Key::derived(&*self.secret_with(theirs)?, purpose))
    }
}

/// An account's keys as they're kept in its backups. Whatever else a newer app put in is kept with them.
#[derive(Clone)]
pub struct Backup(Zeroizing<String>);

impl Backup {
    /// Keys for a new account.
    pub fn new() -> Result<Self> {
        let identity = SecretKey::generate();
        let encryption = EncryptionKey(SecretKey::generate());
        let private = |key: &SecretKey| {
            let der = key.to_pkcs8_der().map_err(|_| Refused)?;
            Ok(Zeroizing::new(encode(der.as_bytes())))
        };
        let (own, other) = (private(&identity)?, private(&encryption.0)?);
        let identity = IdentityKey(identity.into());
        let public = encryption.public();
        let signature = encode(&identity.sign(KEY_PURPOSE, public.as_bytes()));
        // One allocation, so that no part of it stays behind when it grows.
        let mut json = Zeroizing::new(String::with_capacity(1024));
        for part in [
            r#"{"public":{"identityKey":""#,
            &identity.public(),
            r#"","encryptionKey":""#,
            &public,
            r#"","encryptionKeySignature":""#,
            &signature,
            r#""},"private":{"identityKey":""#,
            &own,
            r#"","encryptionKey":""#,
            &other,
            r#""}}"#,
        ] {
            json.push_str(part);
        }
        Ok(Self(json))
    }

    pub(super) fn read(&self) -> Result<Value<'_>> {
        parse(&self.0).ok_or(Refused)
    }

    pub fn public(&self) -> Result<PublicKeys> {
        let all = self.read()?;
        let public = all.get("public").ok_or(Refused)?;
        Ok(PublicKeys {
            identity: public.text("identityKey")?.into(),
            encryption: public.text("encryptionKey")?.into(),
            signature: public.text("encryptionKeySignature")?.into(),
        })
    }

    pub fn identity(&self) -> Result<IdentityKey> {
        IdentityKey::from_text(self.read()?.get("private").ok_or(Refused)?.text("identityKey")?)
    }

    pub fn encryption(&self) -> Result<EncryptionKey> {
        EncryptionKey::from_text(self.read()?.get("private").ok_or(Refused)?.text("encryptionKey")?)
    }

    /// For the server, which can't open it. `export_key` is what logging in gives.
    pub fn seal(&self, export_key: &str) -> Result<String> {
        Ok(self.seal_with(&backup_key(export_key)?, BACKUP_PURPOSE))
    }

    pub fn open(export_key: &str, backup: &str) -> Result<Self> {
        Self::open_with(&backup_key(export_key)?, BACKUP_PURPOSE, backup)
    }

    pub(super) fn seal_with(&self, key: &Key, purpose: &str) -> String {
        let sealed = key.seal(purpose, self.0.as_bytes());
        let (nonce, text) = sealed.split_at(12);
        format!(r#"{{"v":1,"iv":{},"ct":{}}}"#, quoted(&encode(nonce)), quoted(&encode(text)))
    }

    pub(super) fn open_with(key: &Key, purpose: &str, backup: &str) -> Result<Self> {
        let backup = parse(backup).ok_or(Refused)?;
        if backup.whole("v")? != 1 {
            return Err(Refused);
        }
        let mut sealed = super::decode_exact::<12>(backup.text("iv")?)?.to_vec();
        sealed.append(&mut decode(backup.text("ct")?)?);
        let json = String::from_utf8(key.open(purpose, sealed)?).map_err(|_| Refused)?;
        Self::from_json(Zeroizing::new(json))
    }

    /// To keep, encrypted: all of it.
    pub(crate) fn json(&self) -> &str {
        &self.0
    }

    pub(crate) fn from_json(json: Zeroizing<String>) -> Result<Self> {
        let backup = Self(json);
        backup.read()?;
        Ok(backup)
    }
}

fn backup_key(export_key: &str) -> Result<Key> {
    Ok(Key::derived(&Zeroizing::new(decode(export_key)?), BACKUP_PURPOSE))
}

/// 60 digits two people compare, to know that nobody put a key of their own between them. Each is an id
/// and an identity key. Takes some milliseconds, on purpose.
pub fn safety_number(one: (i64, &str), other: (i64, &str)) -> Result<String> {
    let (first, second) = if one.0 <= other.0 { (one, other) } else { (other, one) };
    let groups = [half(first)?, half(second)?].concat();
    Ok(groups.join(" "))
}

fn half((id, identity): (i64, &str)) -> Result<Vec<String>> {
    /// Makes looking for a key with the same digits slow.
    const TIMES: usize = 5200;
    let key = decode(identity)?;
    // The first time over the version and whose it is, then each time over the one before.
    let first = Sha512::new_with_prefix([0, 0]).chain_update(&key).chain_update(id.to_string());
    let mut hash = first.chain_update(&key).finalize();
    for _ in 1..TIMES {
        hash = Sha512::new_with_prefix(hash).chain_update(&key).finalize();
    }
    let groups = hash.as_chunks::<5>().0.iter().take(6);
    let number =
        |group: &[u8; 5]| group.iter().fold(0_u64, |sum, byte| sum << 8 | u64::from(*byte));
    Ok(groups.map(|group| format!("{:05}", number(group) % 100_000)).collect())
}
