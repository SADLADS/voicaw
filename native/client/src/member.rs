//! Who's logged in on this device, as it's kept from one start to the next.
//!
//! Everything here waits for the disk or the system: not for the window's thread.

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::account::{Account, Session};
use crate::device::{Device, Kept, Keyring, Trouble};
use crate::server::{Login, Place};

/// There's one, and whatever it's told is written in the order it was told: a login that's renewed while somebody logs
/// out doesn't come back.
pub struct Member {
    /// None if nothing can be kept: they have to log in at every start.
    device: Option<Arc<Device>>,
    now: Mutex<Option<Kept>>,
}

impl Member {
    /// `folder`: the app's own, if there's a place for one.
    pub fn open(folder: Option<&Path>, keyring: &Keyring) -> Result<Self, Trouble> {
        Self::on(folder.map(|folder| Device::open(folder, keyring)))
    }

    /// Without what a locked keyring has the key of, which is forgotten.
    pub fn start_again(folder: Option<&Path>, keyring: &Keyring) -> Result<Self, Trouble> {
        Self::on(folder.map(|folder| Device::start_again(folder, keyring)))
    }

    fn on(device: Option<Result<Device, Trouble>>) -> Result<Self, Trouble> {
        let device = match device {
            Some(Err(Trouble::KeyringLocked)) => return Err(Trouble::KeyringLocked),
            // A full or a broken disk: better than not starting.
            Some(Err(Trouble::Files(_))) | None => None,
            Some(Ok(device)) => Some(Arc::new(device)),
        };
        let kept = device.as_ref().and_then(|device| device.session().ok().flatten());
        Ok(Self { device, now: Mutex::new(kept) })
    }

    pub fn device(&self) -> Option<&Arc<Device>> {
        self.device.as_ref()
    }

    fn now(&self) -> MutexGuard<'_, Option<Kept>> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whoever's logged in, and to which server.
    pub fn who(&self) -> Option<Kept> {
        self.now().clone()
    }

    fn write(&self, kept: &Kept) -> Result<(), Trouble> {
        self.device
            .as_ref()
            .map_or(Ok(()), |device| device.keep_session(&kept.place, &kept.session))
    }

    /// Somebody logged in. If it can't be kept it still counts until the app's closed.
    pub fn enter(&self, place: Place, session: Session) -> Result<(), Trouble> {
        let mut now = self.now();
        self.write(now.insert(Kept { place, session }))
    }

    /// Changes the one of `session` (a login's), if that's still who's logged in.
    fn change(
        &self,
        session: &str,
        change: impl FnOnce(&mut Session) -> bool,
    ) -> Result<(), Trouble> {
        let mut now = self.now();
        let ours = now.as_mut().filter(|kept| kept.session.login.session == session);
        let Some(kept) = ours else { return Ok(()) };
        if change(&mut kept.session) { self.write(kept) } else { Ok(()) }
    }

    /// The server renewed it: the one before runs out.
    pub fn renew(&self, login: Login) -> Result<(), Trouble> {
        self.change(&login.session.clone(), |now| {
            let is_new = now.login != login;
            now.login = login;
            is_new
        })
    }

    /// The server said how the account is now.
    pub fn update(&self, session: &str, account: Account) -> Result<(), Trouble> {
        self.change(session, |now| {
            let is_new = now.account != account;
            now.account = account;
            is_new
        })
    }

    /// They logged out, or were. Not if somebody else has logged in meanwhile.
    pub fn leave(&self, session: &str) -> Result<(), Trouble> {
        let mut now = self.now();
        if now.as_ref().is_none_or(|kept| kept.session.login.session != session) {
            return Ok(());
        }
        *now = None;
        self.device.as_ref().map_or(Ok(()), |device| device.forget_session())
    }
}

#[cfg(test)]
#[cfg(target_os = "linux")]
mod tests {
    use std::path::PathBuf;
    use std::{env, fs, process};

    use data_encoding::BASE64URL_NOPAD;

    use super::*;
    use crate::encryption::Backup;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = env::temp_dir().join(format!("voicaw-member-{name}-{}", process::id()));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir(&folder).unwrap();
            Self(folder)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn login(session: &str, number: u32) -> Login {
        let claims = format!(r#"{{"id":7,"sid":"{session}","n":{number}}}"#);
        Login::read(&format!("a.{}.b", BASE64URL_NOPAD.encode(claims.as_bytes()))).unwrap()
    }

    fn session(name: &str) -> Session {
        let account = Account { id: 7, username: "ann".into(), ..Account::default() };
        Session { account, login: login(name, 0), keys: Backup::new().unwrap() }
    }

    #[test]
    fn stays_until_they_log_out() {
        let folder = Folder::new("stays");
        let open = || Member::open(Some(&folder.0), &Keyring::None).unwrap();
        let kept = || open().who().map(|kept| kept.session);
        assert!(kept().is_none());
        let member = open();
        member.enter(Place::ours(), session("one")).unwrap();
        member.renew(login("one", 1)).unwrap();
        // Of a login that's over, or of nobody's.
        member.renew(login("two", 2)).unwrap();
        member.leave("two").unwrap();
        assert!(kept().unwrap().login == login("one", 1));
        let account = Account { is_pending: true, ..session("one").account };
        member.update("one", account.clone()).unwrap();
        assert_eq!(kept().unwrap().account, account);

        member.leave("one").unwrap();
        member.renew(login("one", 3)).unwrap();
        assert!(member.who().is_none() && kept().is_none());
    }

    #[test]
    fn somebody_can_log_in_though_nothing_can_be_kept() {
        let folder = Folder::new("nowhere");
        let file = folder.0.join("file");
        fs::write(&file, "").unwrap();
        for folder in [None, Some(file.as_path())] {
            let member = Member::open(folder, &Keyring::None).unwrap();
            assert!(member.device().is_none());
            member.enter(Place::ours(), session("one")).unwrap();
            assert!(member.who().is_some());
        }
    }
}
