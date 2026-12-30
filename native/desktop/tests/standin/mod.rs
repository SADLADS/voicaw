//! A stand-in for the desktop's portal: what all it does has in common.

use std::collections::HashMap;

use zbus::blocking::{Connection, connection::Builder};
use zbus::message::Header;
use zbus::object_server::{Interface, SignalEmitter};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

pub const PLACE: &str = "/org/freedesktop/portal/desktop";

pub type About = HashMap<String, OwnedValue>;

/// The app's, for its request or session named `token`.
pub fn path(kind: &str, asker: &Header<'_>, token: &OwnedValue) -> OwnedObjectPath {
    let asker = asker.sender().unwrap().trim_start_matches(':').replace('.', "_");
    let token = <&str>::try_from(token).unwrap();
    ObjectPath::try_from(format!("{PLACE}/{kind}/{asker}/{token}")).unwrap().into()
}

pub async fn respond(
    on: &SignalEmitter<'_>,
    request: &OwnedObjectPath,
    refused: u32,
    answer: HashMap<&str, Value<'_>>,
) {
    let interface = "org.freedesktop.portal.Request";
    on.connection()
        .emit_signal(None::<&str>, request, interface, "Response", &(refused, answer))
        .await
        .unwrap();
}

/// On the bus with that address, until it's dropped.
pub fn serve(address: &str, portal: impl Interface) -> Connection {
    Builder::address(address)
        .unwrap()
        .serve_at(PLACE, portal)
        .unwrap()
        .name("org.freedesktop.portal.Desktop")
        .unwrap()
        .build()
        .unwrap()
}
