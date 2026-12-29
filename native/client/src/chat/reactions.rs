//! What people reacted with, together (`client/src/utils/reactions.js`).

use std::sync::Arc;

use super::Reaction;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reacted {
    pub emoji: Arc<str>,
    /// Everybody once: two of their devices may have been as quick as each other.
    pub by: Vec<i64>,
}

/// By emoji, in the order each was first used. A poll's votes aren't shown as reactions.
pub fn reacted(reactions: &[Reaction]) -> Vec<Reacted> {
    let mut all: Vec<Reacted> = Vec::new();
    for Reaction { emoji, by, .. } in reactions.iter().filter(|one| !one.emoji.starts_with("poll:"))
    {
        match all.iter_mut().find(|one| one.emoji == *emoji) {
            Some(one) if one.by.contains(by) => {}
            Some(one) => one.by.push(*by),
            None => all.push(Reacted { emoji: emoji.clone(), by: vec![*by] }),
        }
    }
    all
}
