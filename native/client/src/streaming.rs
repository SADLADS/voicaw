//! How a screen is sent into a call: how large, how often, and with how much data (`client/src/voice/streamSettings.js`).

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::settings::or_usual;

/// How high a screen is sent, and no wider than one with sixteen to nine.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Height {
    #[serde(rename = "720")]
    Low,
    #[default]
    #[serde(rename = "1080")]
    High,
    /// As it is.
    #[serde(rename = "source")]
    Source,
}

impl Height {
    pub const ALL: [Self; 3] = [Self::Low, Self::High, Self::Source];

    /// In pixels. None: however high it is.
    pub fn pixels(self) -> Option<u32> {
        match self {
            Self::Low => Some(720),
            Self::High => Some(1080),
            Self::Source => None,
        }
    }
}

/// How often.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(try_from = "u32", into = "u32")]
pub enum Rate {
    /// For reading: what's written stays sharp when there's little room.
    #[default]
    Slow,
    Smooth,
    Fast,
}

impl Rate {
    pub const ALL: [Self; 3] = [Self::Slow, Self::Smooth, Self::Fast];

    pub fn per_second(self) -> u32 {
        match self {
            Self::Slow => 15,
            Self::Smooth => 30,
            Self::Fast => 60,
        }
    }
}

impl From<Rate> for u32 {
    fn from(rate: Rate) -> Self {
        rate.per_second()
    }
}

impl TryFrom<u32> for Rate {
    type Error = &'static str;

    fn try_from(per_second: u32) -> Result<Self, Self::Error> {
        Self::ALL.into_iter().find(|it| it.per_second() == per_second).ok_or("another rate")
    }
}

/// What somebody chose.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default)]
pub struct Quality {
    #[serde(deserialize_with = "or_usual")]
    pub height: Height,
    #[serde(deserialize_with = "or_usual")]
    pub rate: Rate,
}

impl Quality {
    /// The best that `limit` lets through.
    pub fn within(self, limit: Limit) -> Self {
        Self { height: self.height.min(limit.0.height), rate: self.rate.min(limit.0.rate) }
    }

    /// The most that's sent. Each of those who watch gets as much from the server.
    pub fn bits_per_second(self) -> u64 {
        match (self.height, self.rate) {
            (Height::Low, Rate::Slow) => 1_500_000,
            (Height::Low, Rate::Smooth) | (Height::High, Rate::Slow) => 2_500_000,
            (Height::Low, Rate::Fast) | (Height::Source, Rate::Slow) => 4_000_000,
            (Height::High, Rate::Smooth) => 4_500_000,
            (Height::High, Rate::Fast) | (Height::Source, Rate::Smooth) => 7_000_000,
            (Height::Source, Rate::Fast) => 10_000_000,
        }
    }
}

/// The most the server lets anybody send.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limit(Quality);

impl Limit {
    pub const NONE: Self = Self(Quality { height: Height::Source, rate: Rate::Fast });

    pub fn of(most: Quality) -> Self {
        Self(most)
    }

    /// As the server says it. What isn't there, or isn't known, isn't limited.
    pub(crate) fn read(said: &Value) -> Self {
        let height = Height::deserialize(&said["resolution"]).unwrap_or(Height::Source);
        Self(Quality { height, rate: Rate::deserialize(&said["frameRate"]).unwrap_or(Rate::Fast) })
    }

    pub fn most(self) -> Quality {
        self.0
    }

    pub fn allows_height(self, height: Height) -> bool {
        height <= self.0.height
    }

    pub fn allows_rate(self, rate: Rate) -> bool {
        rate <= self.0.rate
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn quality(height: Height, rate: Rate) -> Quality {
        Quality { height, rate }
    }

    #[test]
    fn it_is_kept_and_read() {
        let read = |json| serde_json::from_value::<Quality>(json).unwrap();
        assert_eq!(read(json!({})), quality(Height::High, Rate::Slow));
        let best = quality(Height::Source, Rate::Fast);
        assert_eq!(json!(best), json!({ "height": "source", "rate": 60 }));
        assert_eq!(read(json!(best)), best);
        let half = read(json!({ "height": "4000", "rate": 30 }));
        assert_eq!(half, quality(Height::High, Rate::Smooth));
    }

    #[test]
    fn the_server_has_the_last_word() {
        let said = |said| Limit::read(&said);
        assert_eq!(said(json!(null)), Limit::NONE);
        assert_eq!(said(json!({ "resolution": "8000", "frameRate": 7 })), Limit::NONE);
        let limit = said(json!({ "resolution": "720", "frameRate": 30 }));
        let best = quality(Height::Source, Rate::Fast);
        assert_eq!(best.within(limit), quality(Height::Low, Rate::Smooth));
        assert_eq!(best.within(Limit::NONE), best);
        assert_eq!(
            quality(Height::Low, Rate::Slow).within(limit),
            quality(Height::Low, Rate::Slow)
        );
        assert!(limit.allows_height(Height::Low) && !limit.allows_height(Height::High));
        assert!(limit.allows_rate(Rate::Smooth) && !limit.allows_rate(Rate::Fast));
    }

    #[test]
    fn more_takes_more() {
        let bits = |height| Rate::ALL.map(|rate| quality(height, rate).bits_per_second());
        assert_eq!(bits(Height::Low), [1_500_000, 2_500_000, 4_000_000]);
        assert_eq!(bits(Height::High), [2_500_000, 4_500_000, 7_000_000]);
        assert_eq!(bits(Height::Source), [4_000_000, 7_000_000, 10_000_000]);
        assert_eq!(Height::ALL.map(Height::pixels), [Some(720), Some(1080), None]);
    }
}
