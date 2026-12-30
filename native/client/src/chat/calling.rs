//! The keys of calls. Whoever starts one makes a key for it, which goes to the others encrypted as a message would be: the
//! server, and what carries the sound, never have it (`client/src/voice/callClient.js`).

use zeroize::Zeroizing;

use super::{Chats, Inner, Person, Result, Trouble};
use crate::encryption::{Conversation, random};

pub type CallKey = Zeroizing<[u8; 32]>;

/// Why a group's call isn't to be joined.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unusable {
    /// It was started with a key from before we were here.
    JoinedAfter,
    /// It isn't from who it's said to be from, or they aren't in the group.
    Unverified,
    /// Somebody who has its key has left.
    NotPrivate,
}

/// A group's call, as the server tells of it.
pub(crate) struct Sealed {
    pub call: String,
    pub by: i64,
    pub epoch: i64,
    pub envelope: String,
}

impl Inner {
    fn conversation(&self, person: &Person) -> Result<Conversation> {
        let (_, theirs) = self.contacts.key_of(person)?;
        let theirs = theirs.ok_or_else(|| Trouble::KeyChanged(person.username.clone()))?;
        Ok(Conversation::with(&self.me.encryption, &theirs)?)
    }
}

impl Chats {
    /// For a call to somebody, and how it's sent to them.
    pub(crate) async fn new_call_key(
        &self,
        person: Person,
        call: &str,
    ) -> Result<(CallKey, String)> {
        let call = call.to_owned();
        self.heavy(move |inner| {
            let key = Zeroizing::new(random());
            let conversation = inner.conversation(&person)?;
            let envelope = conversation.seal_call_key(&call, inner.me.id, person.id, &key);
            Ok((key, envelope))
        })
        .await
    }

    /// Of a call from somebody.
    pub(crate) async fn call_key(
        &self,
        person: Person,
        call: &str,
        envelope: &str,
    ) -> Result<CallKey> {
        let (call, envelope) = (call.to_owned(), envelope.to_owned());
        self.heavy(move |inner| {
            let conversation = inner.conversation(&person)?;
            let key = conversation.open_call_key(&call, person.id, inner.me.id, &envelope)?;
            Ok(Zeroizing::new(key))
        })
        .await
    }

    /// For a call in a group, and how it's sent to them: with which of the group's keys.
    pub(crate) async fn new_group_call_key(
        &self,
        group: &str,
        call: &str,
    ) -> Result<(CallKey, i64, String)> {
        let (epoch, group) = self.epoch_now(self.open_group(group).await?).await?;
        let call = call.to_owned();
        self.heavy(move |Inner { me, .. }| {
            let key = Zeroizing::new(random());
            let with = group.key(epoch).ok_or(Trouble::Refused)?;
            let envelope = with.seal_call_key(&call, me.id, &me.identity, &key);
            Ok((key, epoch, envelope))
        })
        .await
    }

    /// Of a call in a group. Only from somebody who's in it now, and only if nobody who's left has its key: otherwise the
    /// server could bring back an old call, or one by somebody who was taken out.
    pub(crate) async fn group_call_key(
        &self,
        group: &str,
        sealed: Sealed,
    ) -> Result<Result<CallKey, Unusable>> {
        let group = self.open_group(group).await?;
        let Sealed { call, by, epoch, envelope } = sealed;
        let opened = self.heavy(move |_| {
            let with = group.key(epoch).ok_or(Unusable::JoinedAfter)?;
            let identity = group.log.identity_of(by).filter(|_| group.log.has(by));
            let identity = identity.ok_or(Unusable::Unverified)?;
            if !group.is_still_private(epoch) {
                return Err(Unusable::NotPrivate);
            }
            let key = with.open_call_key(&call, by, identity, &envelope);
            key.map_err(|_| Unusable::Unverified)
        });
        Ok(opened.await)
    }
}
