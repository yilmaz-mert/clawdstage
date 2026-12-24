//! The card itself. Discord rejects a whole update for one bad field, so every value is brought
//! within its limits here and an empty one is left out.

use serde::{Deserialize, Serialize, Serializer, ser::SerializeStruct};

use crate::{AppError, AppResult};

/// Discord counts UTF-16 units, as JavaScript does.
const MIN_TEXT: usize = 2;
const MAX_TEXT: usize = 128;
const MAX_URL: usize = 256;

/// Serialized as a word in our settings; Discord gets [`ActivityType::code`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ActivityType {
    #[default]
    Playing,
    Watching,
}

impl ActivityType {
    const fn code(self) -> u8 {
        match self {
            Self::Playing => 0,
            Self::Watching => 3,
        }
    }
}

/// Which line stands next to the user's name in the member list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StatusDisplay {
    #[default]
    Name,
    State,
    Details,
}

impl StatusDisplay {
    const fn code(self) -> u8 {
        match self {
            Self::Name => 0,
            Self::State => 1,
            Self::Details => 2,
        }
    }
}

/// An https address whose path ends in a format Discord animates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageUrl(String);

impl ImageUrl {
    pub fn new(url: impl Into<String>) -> AppResult<Self> {
        let url = url.into();
        let animated = url.ends_with(".gif") || url.ends_with(".webp");
        if url.starts_with("https://") && animated && url.len() <= MAX_URL {
            Ok(Self(url))
        } else {
            Err(AppError::InvalidInput(format!(
                "not a usable image address: {url}"
            )))
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub url: ImageUrl,
    /// Hover text. As public as the rest of the card.
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Activity {
    pub kind: ActivityType,
    pub status_display: StatusDisplay,
    pub details: String,
    pub state: String,
    pub large: Option<Image>,
    pub small: Option<Image>,
    /// Unix time in milliseconds.
    pub started_at: Option<u64>,
}

#[derive(Serialize)]
struct Timestamps {
    start: u64,
}

#[derive(Serialize)]
struct Assets<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    large_image: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    large_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    small_image: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    small_text: Option<String>,
}

impl Serialize for Activity {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_struct("Activity", 6)?;
        map.serialize_field("type", &self.kind.code())?;
        map.serialize_field("status_display_type", &self.status_display.code())?;
        if let Some(details) = fit(&self.details) {
            map.serialize_field("details", &details)?;
        }
        if let Some(state) = fit(&self.state) {
            map.serialize_field("state", &state)?;
        }
        if let Some(start) = self.started_at {
            map.serialize_field("timestamps", &Timestamps { start })?;
        }
        if self.large.is_some() || self.small.is_some() {
            let assets = Assets {
                large_image: self.large.as_ref().map(|image| image.url.0.as_str()),
                large_text: self.large.as_ref().and_then(|image| fit(&image.text)),
                small_image: self.small.as_ref().map(|image| image.url.0.as_str()),
                small_text: self.small.as_ref().and_then(|image| fit(&image.text)),
            };
            map.serialize_field("assets", &assets)?;
        }
        map.end()
    }
}

/// Shortens to the limit; `None` when too little is left for Discord to accept.
fn fit(text: &str) -> Option<String> {
    let text = text.trim();
    let units = text.encode_utf16().count();
    if units < MIN_TEXT {
        return None;
    }
    if units <= MAX_TEXT {
        return Some(text.to_owned());
    }
    let mut short = String::new();
    let mut used = 1; // the ellipsis
    for c in text.chars() {
        used += c.len_utf16();
        if used > MAX_TEXT {
            break;
        }
        short.push(c);
    }
    short.push('…');
    Some(short)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn text_is_brought_within_the_limits() {
        assert_eq!(fit("  "), None);
        assert_eq!(fit("x"), None);
        assert_eq!(fit(" ok "), Some("ok".to_owned()));
        assert_eq!(fit(&"a".repeat(128)), Some("a".repeat(128)));
        // An emoji is two UTF-16 units and is never cut in half.
        let long = fit(&"🦀".repeat(100)).unwrap_or_default();
        assert_eq!(long.encode_utf16().count(), 127);
        assert!(long.ends_with("🦀…"));
    }

    #[test]
    fn only_animated_https_images_pass() {
        assert!(ImageUrl::new("https://example.com/a.gif").is_ok());
        assert!(ImageUrl::new("http://example.com/a.gif").is_err());
        assert!(ImageUrl::new("https://example.com/a.png").is_err());
        assert!(ImageUrl::new("https://example.com/a.gif?v=2").is_err());
        assert!(ImageUrl::new(format!("https://example.com/{}.gif", "a".repeat(256))).is_err());
    }

    #[test]
    fn empty_fields_are_left_out() -> AppResult<()> {
        assert_eq!(
            serde_json::to_value(Activity::default())?,
            json!({ "type": 0, "status_display_type": 0 })
        );
        let full = Activity {
            kind: ActivityType::Watching,
            status_display: StatusDisplay::State,
            details: "Details".to_owned(),
            state: "State".to_owned(),
            large: Some(Image {
                url: ImageUrl::new("https://example.com/a.gif")?,
                text: "Large".to_owned(),
            }),
            small: Some(Image {
                url: ImageUrl::new("https://example.com/b.gif")?,
                text: String::new(),
            }),
            started_at: Some(1_700_000_000_000),
        };
        assert_eq!(
            serde_json::to_value(full)?,
            json!({
                "type": 3,
                "status_display_type": 1,
                "details": "Details",
                "state": "State",
                "timestamps": { "start": 1_700_000_000_000_u64 },
                "assets": {
                    "large_image": "https://example.com/a.gif",
                    "large_text": "Large",
                    "small_image": "https://example.com/b.gif",
                },
            })
        );
        Ok(())
    }
}
