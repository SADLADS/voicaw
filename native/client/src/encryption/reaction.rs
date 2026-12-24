//! Reactions, votes and poll answers are all as long, so that their length doesn't tell the server which it is.

use super::{Refused, Result, text};

const LENGTH: usize = 512;

pub(super) fn padded(reaction: &str) -> Result<Vec<u8>> {
    let mut bytes = reaction.as_bytes().to_vec();
    if bytes.is_empty() || bytes.len() > LENGTH || bytes.contains(&0) {
        return Err(Refused);
    }
    bytes.resize(LENGTH, 0);
    Ok(bytes)
}

/// Older apps' were shorter.
pub(super) fn unpadded(mut bytes: Vec<u8>) -> Result<String> {
    let end = bytes.iter().position(|byte| *byte == 0).unwrap_or(bytes.len());
    bytes.truncate(end);
    Some(text(bytes)).filter(|reaction| !reaction.is_empty()).ok_or(Refused)
}
