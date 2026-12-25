//! Logging in, signing up, and what needs the password again (`client/src/services/authService.js`).
//!
//! The server never sees a password or a private key: of the keys it only has copies that are encrypted with what
//! logging in gives, and with the recovery code. Nothing's kept on this device here: that's for the caller.

use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use zeroize::Zeroizing;

use crate::encryption::password::{LoggedIn, Login as Exchange, NewPassword, Registered};
use crate::encryption::{self, Backup, PublicKeys, RecoveryCode, Refused};
use crate::i18n::Language;
use crate::server::{Failure, Login, Server, heavy};

/// The keys are only as safe as the password. The server never sees it, so it's only checked here.
pub const SHORTEST_PASSWORD: usize = 10;

/// Somebody who's logged in.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub struct Account {
    pub id: i64,
    pub username: String,
    pub has_recovery_code: bool,
    /// Waits for an admin to let them in.
    pub is_pending: bool,
    pub has_accepted_terms: bool,
    /// Wrong two-factor codes somebody gave since the last time.
    pub two_factor_failures: u64,
}

/// All that's to be kept on this device: the keys first, then the login.
#[derive(Clone)]
pub struct Session {
    pub account: Account,
    pub login: Login,
    pub keys: Backup,
}

pub enum LogIn {
    Done(Box<Session>),
    TwoFactor(TwoFactor),
}

/// The password was right, but the account wants a code too.
pub struct TwoFactor {
    server: Server,
    export_key: Zeroizing<String>,
    ticket: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Trouble {
    Server(Failure),
    Suspended {
        reason: Option<String>,
    },
    UsernameAndPasswordNeeded,
    UsernameNeeded,
    PasswordNeeded,
    CurrentPasswordNeeded,
    PasswordTooShort,
    WrongLogin,
    WrongCurrentPassword,
    NoRecoveryCode,
    /// The server's answer isn't what it should be.
    LoginFailed,
    KeysLocked,
    KeysLockedWithCode,
    /// The server would give others keys that aren't ours, so that it could read along.
    OtherKeys,
}

impl From<Failure> for Trouble {
    fn from(failure: Failure) -> Self {
        if failure.code() == Some("suspended") {
            let reason = failure.answer["reason"].as_str().filter(|reason| !reason.is_empty());
            return Self::Suspended { reason: reason.map(String::from) };
        }
        Self::Server(failure)
    }
}

impl Trouble {
    /// Which refusal of the server's it is, such as `two_factor_invalid`.
    pub fn code(&self) -> Option<&str> {
        if let Self::Server(failure) = self { failure.code() } else { None }
    }

    pub fn text(&self, language: Language) -> String {
        let key = match self {
            Self::Server(failure) => return failure.text(language, None),
            Self::Suspended { reason: Some(reason) } => {
                return language.text("auth.errors.suspendedBecause", &[("reason", reason)]);
            }
            Self::PasswordTooShort => {
                let count = SHORTEST_PASSWORD as u64;
                return language.plural_text("auth.errors.passwordTooShort", count, &[]);
            }
            Self::Suspended { reason: None } => "suspended",
            Self::UsernameAndPasswordNeeded => "usernameAndPasswordRequired",
            Self::UsernameNeeded => "usernameRequired",
            Self::PasswordNeeded => "passwordRequired",
            Self::CurrentPasswordNeeded => "currentPasswordRequired",
            Self::WrongLogin => "incorrectLogin",
            Self::WrongCurrentPassword => "currentPasswordIncorrect",
            Self::NoRecoveryCode => "notARecoveryCode",
            Self::LoginFailed => "loginFailed",
            Self::KeysLocked => "keysLocked",
            Self::KeysLockedWithCode => "keysLockedWithCode",
            Self::OtherKeys => "publicKeysMismatchLogin",
        };
        language.text(&format!("auth.errors.{key}"), &[])
    }
}

type Result<T, E = Trouble> = std::result::Result<T, E>;

/// Shows the server that we know the password. Works once.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Proof {
    finish_login_request: String,
    client_session_key: Zeroizing<String>,
    login_id: Option<String>,
}

/// The public keys, as the server has them.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Published {
    identity_key: String,
    encryption_key: String,
    encryption_key_signature: String,
}

impl Published {
    fn are(&self, keys: &PublicKeys) -> bool {
        let Self { identity_key, encryption_key, encryption_key_signature } = self;
        *identity_key == keys.identity
            && *encryption_key == keys.encryption
            && *encryption_key_signature == keys.signature
    }
}

impl From<PublicKeys> for Published {
    fn from(keys: PublicKeys) -> Self {
        Self {
            identity_key: keys.identity,
            encryption_key: keys.encryption,
            encryption_key_signature: keys.signature,
        }
    }
}

/// What a finished login, sign-up or recovery answers.
#[derive(Deserialize)]
struct Answer {
    token: String,
    #[serde(flatten)]
    profile: Profile,
}

/// An account, as the server has it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Profile {
    id: i64,
    username: String,
    #[serde(default)]
    has_recovery_code: bool,
    #[serde(default)]
    pending: bool,
    #[serde(default = "yes")]
    terms_accepted: bool,
    #[serde(default)]
    two_factor_failures: u64,
}

fn yes() -> bool {
    true
}

impl From<Profile> for Account {
    fn from(profile: Profile) -> Self {
        Self {
            id: profile.id,
            username: profile.username,
            has_recovery_code: profile.has_recovery_code,
            is_pending: profile.pending,
            has_accepted_terms: profile.terms_accepted,
            two_factor_failures: profile.two_factor_failures,
        }
    }
}

/// How whoever's logged in is now.
pub async fn profile(server: &Server) -> Result<Account, Failure> {
    server.get("profile").send::<Profile>().await.map(Account::from)
}

/// They've accepted that version of the terms of use.
pub async fn accept_terms(server: &Server, version: &str) -> Result<(), Failure> {
    server.post("terms/accept", &json!({ "version": version })).done().await
}

impl Answer {
    fn session(self, keys: Backup) -> Result<Session> {
        let login =
            Login::read(&Zeroizing::new(self.token)).filter(|login| login.user == self.profile.id);
        Ok(Session {
            login: login.ok_or(Trouble::LoginFailed)?,
            keys,
            account: self.profile.into(),
        })
    }
}

/// `fields` as JSON, and what else goes with them.
fn body(fields: impl Serialize, more: Value) -> Result<Value> {
    let mut all = serde_json::to_value(fields).map_err(|_| Trouble::LoginFailed)?;
    if let (Value::Object(all), Value::Object(more)) = (&mut all, more) {
        all.extend(more);
    }
    Ok(all)
}

fn read<T: serde::de::DeserializeOwned>(answer: Value) -> Result<T> {
    serde_json::from_value(answer).map_err(|_| Trouble::LoginFailed)
}

/// Goes through a login up to its last step. None if the password's wrong, or there's nobody of that name:
/// nobody can tell which.
async fn exchange(
    server: &Server,
    username: &str,
    password: &str,
) -> Result<Option<(Proof, Zeroizing<String>)>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Started {
        login_response: String,
        login_id: Option<String>,
    }
    let login = Exchange::start(password).map_err(|Refused| Trouble::LoginFailed)?;
    // `perAttempt`: so that nobody else's login for this name gets in the way of ours.
    let request = json!({
        "startLoginRequest": login.request, "userIdentifier": username, "perAttempt": true,
    });
    let Started { login_response, login_id } =
        server.post("initiatelogin", &request).send().await?;
    let Ok(done) = heavy(move || login.finish(&login_response)).await else { return Ok(None) };
    let LoggedIn { finish, session_key, export_key } = done;
    let proof = Proof { finish_login_request: finish, client_session_key: session_key, login_id };
    Ok(Some((proof, export_key)))
}

pub async fn log_in(server: &Server, username: &str, password: &str) -> Result<LogIn> {
    if username.is_empty() || password.is_empty() {
        return Err(Trouble::UsernameAndPasswordNeeded);
    }
    let (proof, export_key) =
        exchange(server, username, password).await?.ok_or(Trouble::WrongLogin)?;
    let request = body(proof, json!({ "userIdentifier": username }))?;
    let answer: Value = server.post("finaliselogin", &request).as_login(None).send().await?;
    if answer["twoFactor"] == true {
        let ticket = answer["ticket"].as_str().ok_or(Trouble::LoginFailed)?.to_owned();
        return Ok(LogIn::TwoFactor(TwoFactor { server: server.clone(), export_key, ticket }));
    }
    finish(&export_key, answer).map(|session| LogIn::Done(Box::new(session)))
}

/// Opens the account's keys, now that it's logged in.
fn finish(export_key: &str, answer: Value) -> Result<Session> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Keys {
        key_backup: String,
        #[serde(flatten)]
        published: Published,
    }
    let Keys { key_backup, published } = read(answer.clone())?;
    let keys = Backup::open(export_key, &key_backup).map_err(|Refused| Trouble::KeysLocked)?;
    if !published.are(&keys.public().map_err(|Refused| Trouble::KeysLocked)?) {
        return Err(Trouble::OtherKeys);
    }
    read::<Answer>(answer)?.session(keys)
}

impl TwoFactor {
    /// With the authenticator's code, or a backup code. A wrong one (`two_factor_invalid`) can be tried again; after
    /// `two_factor_expired` it's the password first.
    pub async fn finish(&self, code: &str) -> Result<Session> {
        let request = json!({ "ticket": self.ticket, "code": code.trim() });
        let answer = self.server.post("login/two-factor", &request).as_login(None).send().await?;
        finish(&self.export_key, answer)
    }
}

fn check_new(password: &str) -> Result<()> {
    if password.is_empty() {
        return Err(Trouble::PasswordNeeded);
    }
    // Counted as today's app does, so that both take the same ones.
    let is_short = password.encode_utf16().count() < SHORTEST_PASSWORD;
    if is_short { Err(Trouble::PasswordTooShort) } else { Ok(()) }
}

/// Has the server and the password make what a new password needs. `more`: for a new account.
async fn new_password(
    server: &Server,
    username: &str,
    password: &str,
    more: Value,
) -> Result<Registered> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Started {
        registration_response: String,
    }
    let new = NewPassword::start(password).map_err(|Refused| Trouble::LoginFailed)?;
    let request =
        body(json!({ "userIdentifier": username, "registrationRequest": new.request }), more)?;
    let Started { registration_response } =
        server.post("initiateregister", &request).send().await?;
    let made = heavy(move || new.finish(&registration_response)).await;
    made.map_err(|Refused| Trouble::LoginFailed)
}

/// The keys encrypted for a new password. Opened again before they're sent: a bad copy never replaces a good one.
fn backed_up(new: Registered, keys: &Backup) -> Result<Value> {
    let locked = |Refused| Trouble::KeysLocked;
    let backup = keys.seal(&new.export_key).map_err(locked)?;
    Backup::open(&new.export_key, &backup).map_err(locked)?;
    Ok(json!({ "registrationRecord": new.record, "keyBackup": backup }))
}

fn with_code(code: &RecoveryCode, keys: &Backup) -> Value {
    json!({ "recoveryVerifier": code.verifier(), "recoveryBackup": code.seal(keys) })
}

pub struct SignUp<'a> {
    pub username: &'a str,
    pub password: &'a str,
    /// As it was typed: a code, or the whole link.
    pub invite: &'a str,
    /// Why they want to join, if an admin will want to know.
    pub reason: &'a str,
    /// Which terms of use they accepted.
    pub terms: Option<&'a str>,
}

/// Whether somebody new can be called that (`server/usernames.js`, which lower-cases it).
pub fn is_username(typed: &str) -> bool {
    let name = typed.to_lowercase();
    (2..=32).contains(&name.len())
        && !name.contains("..")
        && name.bytes().all(|it| matches!(it, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-'))
}

/// The code of an invite.
pub fn invite_code(typed: &str) -> &str {
    let typed = typed.trim();
    let link = typed.strip_suffix('/').unwrap_or(typed).rsplit_once("/join/");
    let is_code = |code: &&str| {
        (1..=32).contains(&code.len()) && code.bytes().all(|byte| byte.is_ascii_alphanumeric())
    };
    link.map(|(_, code)| code).filter(is_code).unwrap_or(typed)
}

/// A new account, and its recovery code: to be shown once, and kept nowhere.
pub async fn sign_up(server: &Server, new: SignUp<'_>) -> Result<(Session, RecoveryCode)> {
    let SignUp { username, password, .. } = new;
    if username.is_empty() {
        return Err(Trouble::UsernameAndPasswordNeeded);
    }
    check_new(password)?;
    let mut asked = Map::new();
    for (name, value) in [("invite", invite_code(new.invite)), ("reason", new.reason.trim())] {
        if !value.is_empty() {
            asked.insert(name.into(), value.into());
        }
    }
    let first = body(&asked, json!({ "signup": true }))?;
    let made = new_password(server, username, password, first).await?;

    let failed = |Refused| Trouble::LoginFailed;
    let keys = Backup::new().map_err(failed)?;
    let code = RecoveryCode::new();
    let mut request =
        body(Published::from(keys.public().map_err(failed)?), backed_up(made, &keys)?)?;
    request = body(request, with_code(&code, &keys))?;
    request = body(request, asked.into())?;
    request = body(request, json!({ "userIdentifier": username, "acceptedTerms": new.terms }))?;
    let answer: Answer = server.post("finaliseregister", &request).as_login(None).send().await?;
    let mut session = answer.session(keys)?;
    session.account.has_recovery_code = true;
    Ok((session, code))
}

/// Somebody's keys and a proof that they know their password, for changing what depends on it.
async fn unlock(server: &Server, username: &str, password: &str) -> Result<(Proof, Backup)> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Kept {
        key_backup: String,
    }
    if password.is_empty() {
        return Err(Trouble::CurrentPasswordNeeded);
    }
    let (proof, export_key) =
        exchange(server, username, password).await?.ok_or(Trouble::WrongCurrentPassword)?;
    let Kept { key_backup } = server.get("key-backup").send().await?;
    let keys = Backup::open(&export_key, &key_backup).map_err(|Refused| Trouble::KeysLocked)?;
    Ok((proof, keys))
}

/// The server logs all other devices out.
pub async fn change_password(
    server: &Server,
    username: &str,
    current: &str,
    new: &str,
) -> Result<()> {
    check_new(new)?;
    let (proof, keys) = unlock(server, username, current).await?;
    let made = new_password(server, username, new, Value::Null).await?;
    let request = body(proof, backed_up(made, &keys)?)?;
    Ok(server.post("change-password", &request).done().await?)
}

/// From now on it's this code, and no other.
pub async fn save_recovery_code(
    server: &Server,
    username: &str,
    password: &str,
    code: &RecoveryCode,
) -> Result<()> {
    let (proof, keys) = unlock(server, username, password).await?;
    let request = body(proof, with_code(code, &keys))?;
    Ok(server.ask(Method::PUT, "recovery-code").with(&request).done().await?)
}

/// A recovery that's begun: the code was right. Until [`Recovery::finish`] nothing has changed.
pub struct Recovery {
    server: Server,
    username: String,
    password: Zeroizing<String>,
    proof: String,
    keys: Backup,
    /// The one that was used is replaced: it's to be shown, and kept by the person, first.
    pub new_code: RecoveryCode,
    /// Whether [`Recovery::finish`] needs a two-factor code.
    pub needs_two_factor: bool,
}

/// For somebody who's forgotten their password.
pub async fn recover(
    server: &Server,
    username: &str,
    code: &str,
    new_password: &str,
) -> Result<Recovery> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Started {
        recovery_backup: String,
        #[serde(default)]
        two_factor: bool,
        #[serde(flatten)]
        published: Published,
    }
    if username.is_empty() {
        return Err(Trouble::UsernameNeeded);
    }
    let code = RecoveryCode::read(code).ok_or(Trouble::NoRecoveryCode)?;
    check_new(new_password)?;
    let proof = code.proof();
    let request = json!({ "userIdentifier": username, "recoveryAuth": proof });
    let started: Started = server.post("recover/start", &request).as_login(None).send().await?;
    let locked = |Refused| Trouble::KeysLockedWithCode;
    let keys = code.open(&started.recovery_backup).map_err(locked)?;
    if !started.published.are(&keys.public().map_err(locked)?) {
        return Err(Trouble::OtherKeys);
    }
    Ok(Recovery {
        server: server.clone(),
        username: username.to_owned(),
        password: Zeroizing::new(new_password.to_owned()),
        proof,
        keys,
        new_code: RecoveryCode::new(),
        needs_two_factor: started.two_factor,
    })
}

impl Recovery {
    /// Sets the new password and code, and logs in. Can be tried again with another two-factor code.
    pub async fn finish(&self, two_factor_code: &str) -> Result<Session> {
        let Self { server, username, keys, .. } = self;
        let made = new_password(server, username, &self.password, Value::Null).await?;
        let mut request = body(backed_up(made, keys)?, with_code(&self.new_code, keys))?;
        request = body(request, json!({ "userIdentifier": username, "recoveryAuth": self.proof }))?;
        let code = two_factor_code.trim();
        if !code.is_empty() {
            request = body(request, json!({ "twoFactorCode": code }))?;
        }
        let answer: Answer = server.post("recover/finish", &request).as_login(None).send().await?;
        let mut session = answer.session(keys.clone())?;
        session.account.has_recovery_code = true;
        Ok(session)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TwoFactorState {
    pub enabled: bool,
    #[serde(default)]
    pub backup_codes_left: u32,
}

/// What an authenticator app makes its codes of.
pub struct AuthenticatorSecret(Zeroizing<String>);

impl AuthenticatorSecret {
    pub fn new() -> Self {
        let bytes = Zeroizing::new(encryption::random::<20>());
        Self(Zeroizing::new(data_encoding::BASE32_NOPAD.encode(&*bytes)))
    }

    /// To type into the app.
    pub fn text(&self) -> &str {
        &self.0
    }

    /// For the picture the app reads.
    pub fn link(&self, username: &str) -> Zeroizing<String> {
        let mut name = String::from("Voicaw%3A");
        for byte in username.bytes() {
            match byte {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => {
                    name.push(byte.into())
                }
                _ => name.push_str(&format!("%{byte:02X}")),
            }
        }
        Zeroizing::new(format!(
            "otpauth://totp/{name}?secret={}&issuer=Voicaw&algorithm=SHA1&digits=6&period=30",
            *self.0
        ))
    }
}

impl Default for AuthenticatorSecret {
    fn default() -> Self {
        Self::new()
    }
}

pub async fn two_factor(server: &Server) -> Result<TwoFactorState> {
    Ok(server.get("two-factor").send().await?)
}

/// The warning about wrong codes has been seen, on every device.
pub async fn saw_two_factor_failures(server: &Server) -> Result<()> {
    Ok(server.ask(Method::POST, "two-factor/failures/seen").done().await?)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupCodes {
    backup_codes: Vec<String>,
}

/// `code`: that the app makes of this secret, to see that it has it. Gives the backup codes, shown once.
pub async fn enable_two_factor(
    server: &Server,
    username: &str,
    password: &str,
    secret: &AuthenticatorSecret,
    code: &str,
) -> Result<Vec<String>> {
    let (proof, _) = unlock(server, username, password).await?;
    let request = body(proof, json!({ "secret": secret.text(), "code": code.trim() }))?;
    let made: BackupCodes = server.post("two-factor/enable", &request).send().await?;
    Ok(made.backup_codes)
}

pub async fn disable_two_factor(
    server: &Server,
    username: &str,
    password: &str,
    code: &str,
) -> Result<()> {
    let (proof, _) = unlock(server, username, password).await?;
    let request = body(proof, json!({ "code": code.trim() }))?;
    Ok(server.post("two-factor/disable", &request).done().await?)
}

/// The ones from before stop working.
pub async fn new_backup_codes(
    server: &Server,
    username: &str,
    password: &str,
    code: &str,
) -> Result<Vec<String>> {
    let (proof, _) = unlock(server, username, password).await?;
    let request = body(proof, json!({ "code": code.trim() }))?;
    let made: BackupCodes = server.post("two-factor/backup-codes", &request).send().await?;
    Ok(made.backup_codes)
}

/// Deletes the account for good. `group_leaves`: a signed record of leaving each group, by its id. Refused with
/// `groups_changed` if there's another by now, and with its guilds' names if it owns any and they aren't to go too.
pub async fn delete(
    server: &Server,
    username: &str,
    password: &str,
    group_leaves: &Map<String, Value>,
    with_guilds: bool,
) -> Result<()> {
    let (proof, _) = unlock(server, username, password).await?;
    let more = json!({ "groupLeaves": group_leaves, "deleteOwnedGuilds": with_guilds });
    Ok(server.ask(Method::DELETE, "account").with(&body(proof, more)?).done().await?)
}

/// Ends this login on the server too.
pub async fn log_out(server: &Server, login: Login) -> Result<()> {
    Ok(server.ask(Method::POST, "logout").as_login(Some(login)).done().await?)
}

#[cfg(test)]
#[cfg(target_os = "linux")]
mod server_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invites_and_secrets() {
        assert_eq!(invite_code(" https://app.voicaw.com/join/Ab12/ "), "Ab12");
        assert_eq!(invite_code("Ab12"), "Ab12");
        assert_eq!(invite_code("https://x/join/a-b"), "https://x/join/a-b");
        for (name, is_one) in
            [("Ann.b-c_9", true), ("a", false), ("a..b", false), ("zoë", false), ("a b", false)]
        {
            assert_eq!(is_username(name), is_one, "{name}");
        }
        assert!(is_username(&"a".repeat(32)) && !is_username(&"a".repeat(33)));
        let secret = AuthenticatorSecret::new();
        assert_eq!(secret.text().len(), 32);
        assert!(secret.link("zoë.b").starts_with("otpauth://totp/Voicaw%3Azo%C3%AB.b?secret="));
        assert_eq!(check_new("123456789"), Err(Trouble::PasswordTooShort));
        // Two each, as JavaScript counts.
        assert_eq!(check_new("🐴🐴🐴🐴🐴"), Ok(()));
        assert!(Trouble::PasswordTooShort.text(Language::English).contains("10 characters"));
    }
}
