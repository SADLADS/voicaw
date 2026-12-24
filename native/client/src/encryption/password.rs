//! Logging in without the server ever seeing the password (OPAQUE), exactly as the library of today's app and of the
//! server does it (`@serenity-kit/opaque` 0.9).
//!
//! Finishing takes about a second and 64 MB, on purpose: it's what makes guessing a password slow. Not for the
//! window's thread.

use argon2::{Algorithm, Argon2, Params, Version};
use data_encoding::BASE64URL_NOPAD;
use opaque_ke::key_exchange::tripledh::TripleDh;
use opaque_ke::rand::{CryptoRng, Error, RngCore};
use opaque_ke::{
    CipherSuite, ClientLogin, ClientLoginFinishParameters, ClientRegistration,
    ClientRegistrationFinishParameters, CredentialResponse, Identifiers, RegistrationResponse,
    Ristretto255,
};
use zeroize::Zeroizing;

use super::{Refused, Result, fill};

/// The system's random bytes, as this library asks for them.
pub(super) struct System;

impl RngCore for System {
    fn next_u32(&mut self) -> u32 {
        u32::from_ne_bytes(super::random())
    }

    fn next_u64(&mut self) -> u64 {
        u64::from_ne_bytes(super::random())
    }

    fn fill_bytes(&mut self, bytes: &mut [u8]) {
        fill(bytes);
    }

    fn try_fill_bytes(&mut self, bytes: &mut [u8]) -> Result<(), Error> {
        fill(bytes);
        Ok(())
    }
}

impl CryptoRng for System {}

pub(super) struct Suite;

impl CipherSuite for Suite {
    type OprfCs = Ristretto255;
    type KeGroup = Ristretto255;
    type KeyExchange = TripleDh;
    type Ksf = Argon2<'static>;
}

/// "Memory constrained" in RFC 9106: 64 MiB, three times over.
fn slow() -> Result<Argon2<'static>> {
    let params = Params::new(1 << 16, 3, 4, None).map_err(|_| Refused)?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

fn decode(text: &str) -> Result<Vec<u8>> {
    BASE64URL_NOPAD.decode(text.as_bytes()).map_err(|_| Refused)
}

/// A login that's begun.
pub struct Login {
    state: ClientLogin<Suite>,
    password: Zeroizing<String>,
    /// To send to the server.
    pub request: String,
}

/// The password was right, and so is the server.
pub struct LoggedIn {
    /// To send to the server.
    pub finish: String,
    pub session_key: Zeroizing<String>,
    /// What the key backup's encrypted with. The server never has it.
    pub export_key: Zeroizing<String>,
}

impl Login {
    pub fn start(password: &str) -> Result<Self> {
        let password = Zeroizing::new(password.to_owned());
        let started = ClientLogin::start(&mut System, password.as_bytes()).map_err(|_| Refused)?;
        let request = BASE64URL_NOPAD.encode(&started.message.serialize());
        Ok(Self { state: started.state, password, request })
    }

    /// Refused if the password's wrong.
    pub fn finish(self, response: &str) -> Result<LoggedIn> {
        let response = CredentialResponse::deserialize(&decode(response)?).map_err(|_| Refused)?;
        let slow = slow()?;
        let parameters =
            ClientLoginFinishParameters::new(None, Identifiers::default(), Some(&slow));
        let done = self
            .state
            .finish(self.password.as_bytes(), response, parameters)
            .map_err(|_| Refused)?;
        Ok(LoggedIn {
            finish: BASE64URL_NOPAD.encode(&done.message.serialize()),
            session_key: Zeroizing::new(BASE64URL_NOPAD.encode(&done.session_key)),
            export_key: Zeroizing::new(BASE64URL_NOPAD.encode(&done.export_key)),
        })
    }
}

/// A new password that's begun: for a new account, or in place of the one before.
pub struct NewPassword {
    state: ClientRegistration<Suite>,
    password: Zeroizing<String>,
    /// To send to the server.
    pub request: String,
}

pub struct Registered {
    /// To send to the server.
    pub record: String,
    /// As in [`LoggedIn`].
    pub export_key: Zeroizing<String>,
}

impl NewPassword {
    pub fn start(password: &str) -> Result<Self> {
        let password = Zeroizing::new(password.to_owned());
        let started =
            ClientRegistration::start(&mut System, password.as_bytes()).map_err(|_| Refused)?;
        let request = BASE64URL_NOPAD.encode(&started.message.serialize());
        Ok(Self { state: started.state, password, request })
    }

    pub fn finish(self, response: &str) -> Result<Registered> {
        let response =
            RegistrationResponse::deserialize(&decode(response)?).map_err(|_| Refused)?;
        let slow = slow()?;
        let parameters =
            ClientRegistrationFinishParameters::new(Identifiers::default(), Some(&slow));
        let done = self
            .state
            .finish(&mut System, self.password.as_bytes(), response, parameters)
            .map_err(|_| Refused)?;
        Ok(Registered {
            record: BASE64URL_NOPAD.encode(&done.message.serialize()),
            export_key: Zeroizing::new(BASE64URL_NOPAD.encode(&done.export_key)),
        })
    }
}
