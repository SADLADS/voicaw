//! The guilds down the left, in the order somebody has them, some of them in folders (`utils/guildFolders.js`).

use serde::{Deserialize, Serialize};

/// As the server keeps it.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Folder {
    /// Made here: it only has to be another than that person's others.
    pub id: i64,
    /// None: it's called as the guilds in it are.
    pub name: Option<String>,
    /// 0xRRGGBB. None for the theme's.
    pub color: Option<u32>,
    #[serde(rename = "guildIds")]
    pub guilds: Vec<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Guild(i64),
    Folder(Folder),
}

/// Which row it is, whether or not it's in a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Guild(i64),
    Folder(i64),
}

impl Item {
    pub fn key(&self) -> Key {
        match self {
            Self::Guild(id) => Key::Guild(*id),
            Self::Folder(folder) => Key::Folder(folder.id),
        }
    }

    fn holds(&self, guild: i64) -> bool {
        matches!(self, Self::Folder(folder) if folder.guilds.contains(&guild))
    }
}

/// A folder is where its first guild is. One with a single guild left is only that guild, and gone once the rail's saved.
pub fn build(guilds: &[i64], folders: &[Folder]) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    for guild in guilds {
        let Some(folder) = folders.iter().find(|folder| folder.guilds.contains(guild)) else {
            items.push(Item::Guild(*guild));
            continue;
        };
        if items.iter().any(|item| item.key() == Key::Folder(folder.id)) {
            continue;
        }
        let inside: Vec<i64> =
            guilds.iter().filter(|id| folder.guilds.contains(id)).copied().collect();
        items.push(if inside.len() > 1 {
            Item::Folder(Folder { guilds: inside, ..folder.clone() })
        } else {
            Item::Guild(*guild)
        });
    }
    items
}

/// What's saved: every guild in its order, and the folders.
pub fn saved(items: &[Item]) -> (Vec<i64>, Vec<Folder>) {
    let (mut guilds, mut folders) = (Vec::new(), Vec::new());
    for item in items {
        match item {
            Item::Guild(id) => guilds.push(*id),
            Item::Folder(folder) => {
                guilds.extend(&folder.guilds);
                folders.push(folder.clone());
            }
        }
    }
    (guilds, folders)
}

/// One that's drawn, from the top of the rail.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub key: Key,
    /// It's in an open folder.
    pub is_inside: bool,
    /// It's a folder that shows its guilds.
    pub is_open: bool,
    pub top: f32,
    pub bottom: f32,
}

/// Where what's dragged would come to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landing {
    /// In the folder that row is in, if it's in one.
    Before(Key),
    After(Key),
    /// On another guild: the two become a folder.
    Combine(i64),
    Into {
        folder: i64,
        is_first: bool,
    },
    End,
}

/// `rows`: from the top, without what's dragged. While a folder is, only those that aren't in one, with an open folder's
/// row as high as all of it: folders only go between them.
pub fn landing(rows: &[Row], y: f32, is_folder: bool) -> Landing {
    let Some(row) = rows.iter().find(|row| y < row.bottom) else { return Landing::End };
    if y < row.top {
        return Landing::Before(row.key);
    }
    let at = (y - row.top) / (row.bottom - row.top);
    let beside = if at < 0.5 { Landing::Before(row.key) } else { Landing::After(row.key) };
    if is_folder || row.is_inside {
        return beside;
    }
    match row.key {
        Key::Folder(folder) if row.is_open => {
            if at < 0.5 {
                beside
            } else {
                Landing::Into { folder, is_first: true }
            }
        }
        _ if !(0.25..=0.75).contains(&at) => beside,
        Key::Folder(folder) => Landing::Into { folder, is_first: false },
        Key::Guild(guild) => Landing::Combine(guild),
    }
}

/// The rail once `key` is dropped there. None if nothing's moved. `new_id`: a new folder's.
pub fn dropped(items: &[Item], key: Key, landing: Landing, new_id: i64) -> Option<Vec<Item>> {
    let mut next = items.to_vec();
    // Taken out of wherever it was.
    let moved = if let Some(at) = next.iter().position(|item| item.key() == key) {
        next.remove(at)
    } else {
        let Key::Guild(guild) = key else { return None };
        let Item::Folder(folder) = next.iter_mut().find(|item| item.holds(guild))? else {
            return None;
        };
        folder.guilds.retain(|id| *id != guild);
        Item::Guild(guild)
    };
    match (landing, &moved) {
        (Landing::End, _) => next.push(moved),
        (Landing::Combine(on), Item::Guild(guild)) => {
            let at = next.iter().position(|item| item.key() == Key::Guild(on))?;
            let guilds = vec![on, *guild];
            next[at] = Item::Folder(Folder { id: new_id, name: None, color: None, guilds });
        }
        (Landing::Into { folder, is_first }, Item::Guild(guild)) => {
            let into = next.iter_mut().find(|item| item.key() == Key::Folder(folder))?;
            let Item::Folder(into) = into else { return None };
            into.guilds.insert(if is_first { 0 } else { into.guilds.len() }, *guild);
        }
        (Landing::Combine(_) | Landing::Into { .. }, Item::Folder(_)) => return None,
        (Landing::Before(beside) | Landing::After(beside), _) => {
            let offset = usize::from(matches!(landing, Landing::After(_)));
            if let Some(at) = next.iter().position(|item| item.key() == beside) {
                next.insert(at + offset, moved);
            } else {
                let Key::Guild(beside) = beside else { return None };
                let at = next.iter().position(|item| item.holds(beside))?;
                match (&mut next[at], &moved) {
                    (Item::Folder(folder), Item::Guild(guild)) => {
                        let place = folder.guilds.iter().position(|id| *id == beside)?;
                        folder.guilds.insert(place + offset, *guild);
                    }
                    // Folders aren't put into one another.
                    _ => next.insert(at + offset, moved),
                }
            }
        }
    }
    let next: Vec<Item> = next.into_iter().filter_map(without_need).collect();
    (next != items).then_some(next)
}

/// A folder of one guild is that guild, and one of none is nothing.
fn without_need(item: Item) -> Option<Item> {
    match item {
        Item::Folder(folder) if folder.guilds.len() < 2 => {
            folder.guilds.first().copied().map(Item::Guild)
        }
        item => Some(item),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn key(said: &Value) -> Key {
        let (kind, id) = said.as_str().unwrap().split_once(':').unwrap();
        let id = id.parse().unwrap();
        if kind == "f" { Key::Folder(id) } else { Key::Guild(id) }
    }

    fn row(said: &Value) -> Row {
        let edge = |name: &str| said[name].as_f64().unwrap() as f32;
        Row {
            key: key(&said["key"]),
            is_inside: said["folderId"].is_i64(),
            is_open: said["open"] == true,
            top: edge("top"),
            bottom: edge("bottom"),
        }
    }

    fn landed(said: &Value) -> Landing {
        let id = || said["id"].as_i64().unwrap();
        match said["type"].as_str().unwrap() {
            "before" => Landing::Before(key(&said["key"])),
            "after" => Landing::After(key(&said["key"])),
            "combine" => Landing::Combine(id()),
            "into" => Landing::Into { folder: id(), is_first: said["start"] == true },
            _ => Landing::End,
        }
    }

    fn as_saved(items: &[Item]) -> Value {
        let (guilds, folders) = saved(items);
        json!({ "guildIds": guilds, "folders": folders })
    }

    #[test]
    fn as_todays_app_has_it() {
        // Made by vectors/guilds.mjs.
        let today = include_str!("../../../vectors/data/guilds.json");
        let today: Value = serde_json::from_str(today).unwrap();
        for case in today["built"].as_array().unwrap() {
            let guilds: Vec<i64> = Deserialize::deserialize(&case["guilds"]).unwrap();
            let folders: Vec<Folder> = Deserialize::deserialize(&case["folders"]).unwrap();
            assert_eq!(as_saved(&build(&guilds, &folders)), case["rail"], "{case}");
        }
        let rows: Vec<Row> = today["rows"].as_array().unwrap().iter().map(row).collect();
        for case in today["landings"].as_array().unwrap() {
            let y = case["y"].as_f64().unwrap() as f32;
            assert_eq!(landing(&rows, y, case["folder"] == true), landed(&case["to"]), "{case}");
        }
        let guilds: Vec<i64> = Deserialize::deserialize(&today["guilds"]).unwrap();
        let folders: Vec<Folder> = Deserialize::deserialize(&today["folders"]).unwrap();
        let items = build(&guilds, &folders);
        let drops = today["drops"].as_array().unwrap();
        assert!(drops.len() > 100);
        for case in drops {
            let after = dropped(&items, key(&case["key"]), landed(&case["to"]), 99);
            assert_eq!(json!(after.as_deref().map(as_saved)), case["after"], "{case}");
        }
    }
}
