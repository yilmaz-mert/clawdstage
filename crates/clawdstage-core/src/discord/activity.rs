//! The card itself. Discord rejects a whole update for one bad field, so every value is brought
//! within its limits here and an empty one is left out.

use std::net::Ipv4Addr;

use serde::{Deserialize, Serialize, Serializer, ser::SerializeStruct};

use crate::{AppError, AppResult};

/// Discord counts UTF-16 units, as JavaScript does.
const MIN_TEXT: usize = 2;
const MAX_TEXT: usize = 128;
const MAX_URL: usize = 256;
pub const MAX_BUTTONS: usize = 2;
const MAX_LABEL: usize = 32;
const MAX_LINK: usize = 512;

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

/// A link under the card. As public as the rest of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Button {
    label: String,
    url: String,
}

impl Button {
    pub fn new(label: &str, url: &str) -> AppResult<Self> {
        let (label, url) = (label.trim(), url.trim());
        if Self::is_label(label) && Self::is_link(url) {
            Ok(Self {
                label: label.to_owned(),
                url: url.to_owned(),
            })
        } else {
            Err(AppError::BadButton)
        }
    }

    /// A button with the name of a project, as much of it as there is room for.
    pub fn to_project(name: &str, url: &str) -> Option<Self> {
        let label = fit(name, MAX_LABEL).unwrap_or_else(|| "GitHub".to_owned());
        Self::new(&label, url).ok()
    }

    /// Whether both lead to the same place. GitHub does not tell capital from small letters.
    pub fn leads_where(&self, other: &Self) -> bool {
        self.url.eq_ignore_ascii_case(&other.url)
    }

    /// Whether Discord takes this text, which has no space around it, for a button.
    pub fn is_label(text: &str) -> bool {
        (MIN_TEXT..=MAX_LABEL).contains(&text.encode_utf16().count())
            && !text.contains(char::is_control)
    }

    /// Whether this is a complete https address. A user name or password in it would be published.
    pub fn is_link(url: &str) -> bool {
        let Some(rest) = url.strip_prefix("https://") else {
            return false;
        };
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (server, path) = rest.split_at(end);
        let (host, port) = match server.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (server, None),
        };
        let is_host = host.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
        });
        // As browsers see it, a server whose last part is a number is an IP address.
        let last = host.rsplit('.').next().unwrap_or_default();
        let is_number = last.bytes().all(|byte| byte.is_ascii_digit())
            || last
                .strip_prefix("0x")
                .is_some_and(|hex| hex.bytes().all(|byte| byte.is_ascii_hexdigit()));
        let is_host = is_host && (!is_number || host.parse::<Ipv4Addr>().is_ok());
        let is_port = port.is_none_or(|port| {
            port.bytes().all(|byte| byte.is_ascii_digit())
                && port.parse::<u16>().is_ok_and(|port| port != 0)
        });
        url.len() <= MAX_LINK && is_host && is_port && is_path(path)
    }
}

/// The characters RFC 3986 allows behind the server; others have to be percent-encoded.
fn is_path(path: &str) -> bool {
    let encoded = path.split('%').skip(1).all(|rest| {
        rest.as_bytes()
            .get(..2)
            .is_some_and(|digits| digits.iter().all(u8::is_ascii_hexdigit))
    });
    encoded
        && path.matches('#').count() <= 1
        && path
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:@/?#%".contains(&byte))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Activity {
    pub kind: ActivityType,
    pub status_display: StatusDisplay,
    pub details: String,
    pub state: String,
    pub large: Option<Image>,
    /// Unix time in milliseconds.
    pub started_at: Option<u64>,
    /// Discord shows the first two.
    pub buttons: Vec<Button>,
}

#[derive(Serialize)]
struct Timestamps {
    start: u64,
}

#[derive(Serialize)]
struct Assets<'a> {
    large_image: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    large_text: Option<String>,
}

impl Serialize for Activity {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_struct("Activity", 7)?;
        map.serialize_field("type", &self.kind.code())?;
        map.serialize_field("status_display_type", &self.status_display.code())?;
        if let Some(details) = fit(&self.details, MAX_TEXT) {
            map.serialize_field("details", &details)?;
        }
        if let Some(state) = fit(&self.state, MAX_TEXT) {
            map.serialize_field("state", &state)?;
        }
        if let Some(start) = self.started_at {
            map.serialize_field("timestamps", &Timestamps { start })?;
        }
        if let Some(image) = &self.large {
            let assets = Assets {
                large_image: &image.url.0,
                large_text: fit(&image.text, MAX_TEXT),
            };
            map.serialize_field("assets", &assets)?;
        }
        let buttons: Vec<&Button> = self.buttons.iter().take(MAX_BUTTONS).collect();
        if !buttons.is_empty() {
            map.serialize_field("buttons", &buttons)?;
        }
        map.end()
    }
}

/// Shortens to the limit; `None` when too little is left for Discord to accept.
fn fit(text: &str, limit: usize) -> Option<String> {
    let text = text.trim();
    let units = text.encode_utf16().count();
    if units < MIN_TEXT {
        return None;
    }
    if units <= limit {
        return Some(text.to_owned());
    }
    let mut short = String::new();
    let mut used = 1; // the ellipsis
    for c in text.chars() {
        used += c.len_utf16();
        if used > limit {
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
        assert_eq!(fit("  ", MAX_TEXT), None);
        assert_eq!(fit("x", MAX_TEXT), None);
        assert_eq!(fit(" ok ", MAX_TEXT), Some("ok".to_owned()));
        assert_eq!(fit(&"a".repeat(128), MAX_TEXT), Some("a".repeat(128)));
        // An emoji is two UTF-16 units and is never cut in half.
        let long = fit(&"🦀".repeat(100), MAX_TEXT).unwrap_or_default();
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
    fn a_button_has_a_short_label() {
        let accepted = |label: &str| Button::new(label, "https://example.com").is_ok();
        for good in [
            "ab",
            " GitHub ",
            "Çok güzel",
            "🦀",
            &"a".repeat(32),
            &"🦀".repeat(16),
        ] {
            assert!(accepted(good), "{good}");
        }
        for bad in [
            "",
            "a",
            " a ",
            "a\nb",
            "a\u{7}b",
            &"a".repeat(33),
            &format!("{}a", "🦀".repeat(16)),
        ] {
            assert!(!accepted(bad), "{bad:?}");
        }
    }

    #[test]
    fn a_button_leads_to_an_https_address_and_nowhere_else() {
        let accepted = |url: &str| Button::new("GitHub", url).is_ok();
        let long = |length: usize| format!("https://example.com/{}", "a".repeat(length - 20));
        for good in [
            "https://github.com/yilmaz-mert",
            " https://example.com ",
            "https://example.com:8443/a%20b/?q=1&r=(x)#top",
            "https://medium.com/@somebody",
            "https://my_name.xn--rnek-5qa.com",
            "https://192.0.2.1/x",
            "https://1.example",
            &long(512),
        ] {
            assert!(accepted(good), "{good}");
        }
        for bad in [
            "",
            "https://",
            "https:///path",
            "https://?q",
            "https://a..b",
            "https://256.1.1.1",
            "https://1.2.3.4.5",
            "https://example.123",
            "https://example.0x1f",
            "https://example.com:",
            "https://example.com:0",
            "https://example.com:99999",
            "http://example.com",
            "HTTPS://example.com",
            "javascript:alert(1)",
            "file:///C:/x",
            "discord://example.com",
            "example.com",
            "https://example.com/a b",
            "https://example.com/a\nb",
            "https://example.com/a\u{7f}",
            r"https://example.com\x",
            "https://example.com/<b>",
            "https://example.com/ö",
            "https://örnek.com",
            "https://example.com/100%",
            "https://example.com/%zz",
            "https://example.com/#a#b",
            // The password would be on the card for everyone.
            "https://me:secret@example.com",
            "https://me@example.com",
            &long(513),
        ] {
            assert!(!accepted(bad), "{bad:?}");
        }
    }

    #[test]
    fn the_name_of_a_project_is_made_to_fit_on_its_button() {
        let label = |name: &str| {
            Button::to_project(name, "https://github.com/me/app").map(|button| button.label)
        };
        assert_eq!(label("app").as_deref(), Some("app"));
        assert_eq!(label(&"a".repeat(32)), Some("a".repeat(32)));
        assert_eq!(label(&"a".repeat(33)), Some(format!("{}…", "a".repeat(31))));
        // Too short for Discord.
        assert_eq!(label("x").as_deref(), Some("GitHub"));
        assert_eq!(Button::to_project("app", "http://github.com/me/app"), None);
    }

    #[test]
    fn what_is_wrong_with_a_button_is_said_without_repeating_it() {
        let error = Button::new("private words", "http://private.example")
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert!(
            error.contains("https://") && !error.contains("private"),
            "{error}"
        );
    }

    #[test]
    fn no_more_than_two_buttons_are_sent() -> AppResult<()> {
        let sent = |count: usize| -> AppResult<serde_json::Value> {
            let buttons = (1..=count)
                .map(|n| Button::new(&format!("No {n}"), &format!("https://example.com/{n}")))
                .collect::<AppResult<_>>()?;
            let activity = Activity {
                buttons,
                ..Activity::default()
            };
            Ok(serde_json::to_value(activity)?["buttons"].clone())
        };
        let button = |n: u8| json!({ "label": format!("No {n}"), "url": format!("https://example.com/{n}") });
        assert_eq!(sent(0)?, json!(null));
        assert_eq!(sent(1)?, json!([button(1)]));
        assert_eq!(sent(2)?, json!([button(1), button(2)]));
        assert_eq!(sent(3)?, json!([button(1), button(2)]));
        Ok(())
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
            started_at: Some(1_700_000_000_000),
            buttons: vec![Button::new("GitHub", "https://github.com")?],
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
                },
                "buttons": [{ "label": "GitHub", "url": "https://github.com" }],
            })
        );
        Ok(())
    }
}
