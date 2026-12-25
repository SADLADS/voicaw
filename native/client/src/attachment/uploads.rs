//! Which uploads a message names. The server can't read that in an encrypted one, and deletes those that no message
//! needs any more: it's told their file names (`client/src/services/dmService.js`).

use std::sync::LazyLock;

use regex::Regex;

use super::Address;

/// Each once, its smaller picture too.
pub fn uploads_in(text: &str) -> Vec<String> {
    static EMBED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"!\[(?:\\.|[^\]\\])*\]\(([^)\s]+)\)").expect("it's a pattern")
    });
    let mut uploads: Vec<String> = Vec::new();
    for found in EMBED.captures_iter(text) {
        let Some(address) = Address::read(&found[1]) else { continue };
        for url in [Some(address.url), address.poster].into_iter().flatten() {
            let Some((_, name)) = url.rsplit_once("/uploads/") else { continue };
            if !uploads.iter().any(|upload| upload == name) {
                uploads.push(name.to_owned());
            }
        }
    }
    uploads
}
