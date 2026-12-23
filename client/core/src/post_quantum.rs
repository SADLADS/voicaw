// ML-KEM-768 and ML-DSA-65 for client/src/services/postQuantum.js (docs/post-quantum.md), which
// puts them together with P-256. Only this mathematics is here: the P-256 and AES keys are
// WebCrypto's and can't be taken out of it, which having them here would need.
//
// RustCrypto's ml-kem and ml-dsa crates (not independently audited), tested against NIST's
// vectors. Secrets are wiped from the WebAssembly's memory after use, which JavaScript can't do.

use ml_dsa::{signature::Keypair, MlDsa65, SigningKey};
use ml_kem::{
    kem::{Decapsulate, Key, KeyExport},
    DecapsulationKey, EncapsulationKey, MlKem768,
};
use zeroize::Zeroizing;

pub const KEM_CIPHERTEXT_BYTES: usize = 1088;

fn decapsulation_key(seed: &[u8]) -> Option<DecapsulationKey<MlKem768>> {
    let seed = Zeroizing::new(<[u8; 64]>::try_from(seed).ok()?);
    Some(DecapsulationKey::from_seed((*seed).into()))
}

/// The ML-KEM public key (1184 bytes) of a 64-byte seed. None if it's another length.
pub fn kem_public_key(seed: &[u8]) -> Option<Vec<u8>> {
    Some(decapsulation_key(seed)?.encapsulation_key().to_bytes().to_vec())
}

/// Makes a secret only the owner of `public_key` can open: the ciphertext, then the 32-byte
/// secret. None if the key is malformed (FIPS 203's checks). `random` must be 32 new random
/// bytes, never used for anything else.
pub fn kem_encapsulate(public_key: &[u8], random: &[u8; 32]) -> Option<Zeroizing<Vec<u8>>> {
    let key = Key::<EncapsulationKey<MlKem768>>::try_from(public_key).ok()?;
    let random = Zeroizing::new((*random).into());
    let (ciphertext, secret) = EncapsulationKey::<MlKem768>::new(&key).ok()?.encapsulate_deterministic(&random);
    let secret = Zeroizing::new(secret);
    let mut out = Zeroizing::new(Vec::with_capacity(KEM_CIPHERTEXT_BYTES + 32));
    out.extend_from_slice(&ciphertext);
    out.extend_from_slice(&secret);
    Some(out)
}

/// The secret in a ciphertext, by the seed of the key it was made for. A wrong ciphertext gives
/// a wrong secret, not an error (FIPS 203). None if either is the wrong length.
pub fn kem_decapsulate(seed: &[u8], ciphertext: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
    let secret = Zeroizing::new(decapsulation_key(seed)?.decapsulate_slice(ciphertext).ok()?);
    Some(Zeroizing::new(secret.to_vec()))
}

/// The ML-DSA public key (1952 bytes) of a 32-byte seed. None if it's another length.
pub fn dsa_public_key(seed: &[u8]) -> Option<Vec<u8>> {
    let seed = Zeroizing::new(<[u8; 32]>::try_from(seed).ok()?);
    let seed = Zeroizing::new((*seed).into());
    Some(SigningKey::<MlDsa65>::from_seed(&seed).verifying_key().encode().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};
    #[allow(deprecated)]
    use ml_kem::ExpandedKeyEncoding;
    use serde_json::Value;

    fn vectors(kind: &str) -> Vec<Value> {
        let all: Value = serde_json::from_str(include_str!("../../src/test/nistVectors.json")).unwrap();
        let list = all[kind].as_array().unwrap().clone();
        assert!(!list.is_empty());
        list
    }

    fn bytes(test: &Value, field: &str) -> Vec<u8> {
        STANDARD.decode(test[field].as_str().unwrap()).unwrap()
    }

    #[test]
    fn makes_nists_ml_kem_keys() {
        for t in vectors("kemKeygen") {
            let seed = [bytes(&t, "d"), bytes(&t, "z")].concat();
            assert_eq!(kem_public_key(&seed).unwrap(), bytes(&t, "ek"));
        }
        assert!(kem_public_key(&[0; 63]).is_none());
    }

    #[test]
    fn encapsulates_as_nist_does() {
        for t in vectors("kemEncapsulate") {
            let made = kem_encapsulate(&bytes(&t, "ek"), &bytes(&t, "m").try_into().unwrap()).unwrap();
            assert_eq!(*made, [bytes(&t, "c"), bytes(&t, "k")].concat());
        }
    }

    // NIST's keys here are in the expanded form, not seeds, so this tests the crate directly.
    #[test]
    #[allow(deprecated)]
    fn decapsulates_as_nist_does_a_changed_ciphertext_too() {
        for t in vectors("kemDecapsulate") {
            let key = bytes(&t, "dk");
            let key = DecapsulationKey::<MlKem768>::from_expanded_bytes(key[..].try_into().unwrap()).unwrap();
            assert_eq!(key.decapsulate_slice(&bytes(&t, "c")).unwrap()[..], bytes(&t, "k"));
        }
    }

    #[test]
    fn opens_what_it_made() {
        let seed = [7; 64];
        let made = kem_encapsulate(&kem_public_key(&seed).unwrap(), &[9; 32]).unwrap();
        let (ciphertext, secret) = made.split_at(KEM_CIPHERTEXT_BYTES);
        assert_eq!(*kem_decapsulate(&seed, ciphertext).unwrap(), secret);
        assert_ne!(*kem_decapsulate(&[8; 64], ciphertext).unwrap(), secret);
        assert!(kem_decapsulate(&seed, &ciphertext[1..]).is_none());
        assert!(kem_decapsulate(&seed[1..], ciphertext).is_none());
    }

    #[test]
    fn refuses_malformed_public_keys() {
        for t in vectors("kemBadKeys") {
            assert!(kem_encapsulate(&bytes(&t, "ek"), &[1; 32]).is_none());
        }
        assert!(kem_encapsulate(&[0; 10], &[1; 32]).is_none());
    }

    #[test]
    fn makes_nists_ml_dsa_keys() {
        for t in vectors("dsaKeygen") {
            assert_eq!(dsa_public_key(&bytes(&t, "seed")).unwrap(), bytes(&t, "pk"));
        }
        assert!(dsa_public_key(&[0; 31]).is_none());
    }
}
