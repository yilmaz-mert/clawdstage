//! Who we are to the outside world. A rename or a move of the artwork is a change to this file only.

pub const APP_NAME: &str = "ClawdStage";

/// Where a button on the card leads, if the user wants one.
pub const PROJECT_URL: &str = "https://github.com/yilmaz-mert/clawdstage";

/// Public by design: Discord shows it to anyone who sees the card.
pub const DISCORD_CLIENT_ID: &str = "1585705796497440780";

/// Pinned to a tag that is never moved. Discord and the CDN both cache by URL.
pub const ASSET_BASE_URL: &str =
    "https://cdn.jsdelivr.net/gh/yilmaz-mert/clawdstage@assets-v0.2.0/assets/v1";
