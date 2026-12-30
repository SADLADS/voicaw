//! How loud each person's voice, or the sound of their screen, is on this device, on top of how loud everything is (`client/src/voice/userVolumes.js`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::server::Place;

/// Twice as loud as they are.
pub const LOUDEST: f32 = 2.;
const USUAL: f32 = 1.;

/// By the server's address, and then by who it is: only those who aren't as loud as they are.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(transparent)]
pub struct Volumes(BTreeMap<String, BTreeMap<i64, f32>>);

impl Volumes {
    pub fn of(&self, server: &Place, person: i64) -> f32 {
        let there = self.0.get(server.api().as_str());
        there.and_then(|all| all.get(&person)).map_or(USUAL, |volume| volume.clamp(0., LOUDEST))
    }

    pub fn set(&mut self, server: &Place, person: i64, volume: f32) {
        let there = self.0.entry(server.api().to_string()).or_default();
        if volume == USUAL {
            there.remove(&person);
        } else {
            there.insert(person, volume.clamp(0., LOUDEST));
        }
        self.0.retain(|_, all| !all.is_empty());
    }

    /// Everybody's there, by how a call knows them.
    pub fn on(&self, server: &Place) -> BTreeMap<String, f32> {
        let there = self.0.get(server.api().as_str()).into_iter().flatten();
        there.map(|(person, _)| (person.to_string(), self.of(server, *person))).collect()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn each_is_kept_for_their_server() {
        let there = Place::new("https://there.test/api/", "wss://there.test/").unwrap();
        let ours = Place::ours();
        let mut all = Volumes::default();
        all.set(&ours, 7, 0.25);
        all.set(&ours, 8, 9.);
        all.set(&there, 7, 0.);
        assert_eq!([all.of(&ours, 7), all.of(&ours, 8), all.of(&ours, 9)], [0.25, 2., 1.]);
        assert_eq!([all.of(&there, 7), all.of(&there, 8)], [0., 1.]);
        let kept = serde_json::to_value(&all).unwrap();
        assert_eq!(serde_json::from_value::<Volumes>(kept).unwrap(), all);
        assert_eq!(all.on(&ours), [("7".to_owned(), 0.25), ("8".to_owned(), 2.)].into());
        // As loud as they are: nothing to be kept.
        all.set(&there, 7, 1.);
        assert_eq!(
            serde_json::to_value(&all).unwrap(),
            json!({ (ours.api().as_str()): { "7": 0.25, "8": 2. } })
        );
    }
}
