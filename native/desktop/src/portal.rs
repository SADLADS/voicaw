//! Asking the desktop's portal: what it hands out only once the person has said yes, in a dialog of its own.

use std::collections::HashMap;
use std::time::Duration;

use futures::StreamExt;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::{
    Connection, MatchRule, Message, MessageStream, Result, connection::Builder, message, proxy,
};

use crate::{App, Place};

/// The system may have to start what does it first. Not how long the person has.
const ANSWERS_WITHIN: Duration = Duration::from_secs(10);
const NAME: &str = "org.freedesktop.portal.Desktop";

pub type About<'a> = HashMap<&'a str, Value<'a>>;
pub type Answer = HashMap<String, OwnedValue>;

/// Says which app this is, for one that isn't in a sandbox.
#[proxy(
    interface = "org.freedesktop.host.portal.Registry",
    default_service = "org.freedesktop.portal.Desktop",
    default_path = "/org/freedesktop/portal/desktop",
    gen_blocking = false
)]
trait Registry {
    fn register(&self, app: &str, options: About<'_>) -> Result<()>;
}

/// All that's asked ends with it, a dialog that's open too.
pub struct Portal {
    /// All it says, in one, from before it's asked anything.
    pub said: MessageStream,
}

impl Portal {
    pub async fn new(app: &App, place: &Place) -> Result<(Self, Connection)> {
        let builder = match place {
            Place::Desktop => Builder::session()?,
            Place::Bus(address) => Builder::address(address.as_str())?,
        };
        let connection = builder.method_timeout(ANSWERS_WITHIN).build().await?;
        let rule = MatchRule::builder().msg_type(message::Type::Signal).sender(NAME)?.build();
        let said = MessageStream::for_match_rule(rule, &connection, None).await?;
        // Older ones don't have this, and work it out.
        let _ = RegistryProxy::new(&connection).await?.register(&app.id, HashMap::new()).await;
        Ok((Self { said }, connection))
    }

    /// What it says to a request, when it's done. None if the person said no.
    pub async fn answer(&mut self, request: &ObjectPath<'_>) -> Result<Option<Answer>> {
        let is_it = |message: &Message| {
            let header = message.header();
            header.path() == Some(request)
                && header.member().is_some_and(|member| member.as_str() == "Response")
        };
        while let Some(message) = self.said.next().await {
            let message = message?;
            if is_it(&message) {
                return match message.body().deserialize::<(u32, Answer)>()? {
                    (0, answer) => Ok(Some(answer)),
                    (1, _) => Ok(None),
                    _ => Err(zbus::Error::InvalidReply),
                };
            }
        }
        Err(zbus::Error::InvalidReply)
    }

    /// The session that a request was for.
    pub async fn session(&mut self, request: &ObjectPath<'_>) -> Result<OwnedObjectPath> {
        let mut created = self.answer(request).await?.unwrap_or_default();
        let path = created.remove("session_handle").ok_or(zbus::Error::InvalidReply)?;
        // A plain text, whatever it's documented as.
        Ok(ObjectPath::try_from(String::try_from(path)?)?.into())
    }
}

/// Whether it says that the session's over.
pub fn is_end(message: &Message, session: &ObjectPath<'_>) -> bool {
    let header = message.header();
    header.member().is_some_and(|member| member.as_str() == "Closed")
        && header.path() == Some(session)
}
