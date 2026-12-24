//! `clawdstage probe`: puts a card with constant text on the user's profile, to see with one's own
//! eyes what Discord does with it. Nothing about the user's work is read or shown.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use clawdstage_core::{
    AppError, AppResult,
    discord::{Activity, ActivityType, DiscordClient, Image, ImageUrl, StatusDisplay},
    identity,
};

const HELP: &str = "clawdstage probe [options]
  --type playing|watching         kind of activity (default: playing)
  --display name|state|details    line shown in the member list (default: name)
  --no-timer                      send no start time
  --seconds N                     take the card down after N seconds (default: until Ctrl+C)
  --tour                          every type and display in turn, N seconds each (default: 20)";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Options {
    kind: ActivityType,
    display: StatusDisplay,
    timer: bool,
    seconds: Option<u64>,
    tour: bool,
}

pub async fn run(args: &[String]) -> AppResult<()> {
    if args.iter().any(|arg| arg == "--help") {
        tracing::info!("{HELP}");
        return Ok(());
    }
    let options = parse(args)?;
    let mut discord = DiscordClient::connect(identity::DISCORD_CLIENT_ID).await?;
    tracing::info!("connected to Discord");
    let started_at = options.timer.then(now_ms).transpose()?;

    let steps = if options.tour {
        tour()
    } else {
        vec![(options.kind, options.display)]
    };
    let stay = if options.tour {
        Some(options.seconds.unwrap_or(20))
    } else {
        options.seconds
    };
    for (kind, status) in steps {
        discord
            .set_activity(Some(&card(kind, status, started_at)?))
            .await?;
        tracing::info!(?kind, ?status, timer = options.timer, "card is up");
        tokio::select! {
            error = discord.closed() => return Err(error),
            stop = tokio::signal::ctrl_c() => {
                stop?;
                break;
            }
            () = wait(stay) => {}
        }
    }
    discord.set_activity(None).await?;
    tracing::info!("card taken down");
    Ok(())
}

async fn wait(seconds: Option<u64>) {
    match seconds {
        Some(seconds) => tokio::time::sleep(Duration::from_secs(seconds)).await,
        None => std::future::pending().await,
    }
}

fn now_ms() -> AppResult<u64> {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(std::io::Error::other)?;
    u64::try_from(since.as_millis()).map_err(|error| std::io::Error::other(error).into())
}

fn tour() -> Vec<(ActivityType, StatusDisplay)> {
    let displays = [
        StatusDisplay::Name,
        StatusDisplay::State,
        StatusDisplay::Details,
    ];
    [ActivityType::Playing, ActivityType::Watching]
        .into_iter()
        .flat_map(|kind| displays.map(|display| (kind, display)))
        .collect()
}

/// Every line names itself, so what the member list shows tells where it came from.
fn card(
    kind: ActivityType,
    display: StatusDisplay,
    started_at: Option<u64>,
) -> AppResult<Activity> {
    let image = |file: &str, text: &str| -> AppResult<Image> {
        Ok(Image {
            url: ImageUrl::new(format!("{}/{file}", identity::ASSET_BASE_URL))?,
            text: text.to_owned(),
        })
    };
    Ok(Activity {
        kind,
        status_display: display,
        details: format!("details line ({kind:?})"),
        state: format!("state line (display: {display:?})"),
        large: Some(image("thinking-hatching-plain.gif", "large image text")?),
        small: Some(image("busy.gif", "small image text")?),
        started_at,
    })
}

fn parse(args: &[String]) -> AppResult<Options> {
    let mut options = Options {
        kind: ActivityType::default(),
        display: StatusDisplay::default(),
        timer: true,
        seconds: None,
        tour: false,
    };
    let mut args = args.iter().map(String::as_str);
    while let Some(arg) = args.next() {
        match arg {
            "--no-timer" => options.timer = false,
            "--tour" => options.tour = true,
            "--type" => {
                options.kind = match args.next() {
                    Some("playing") => ActivityType::Playing,
                    Some("watching") => ActivityType::Watching,
                    other => return Err(bad_value(arg, other)),
                }
            }
            "--display" => {
                options.display = match args.next() {
                    Some("name") => StatusDisplay::Name,
                    Some("state") => StatusDisplay::State,
                    Some("details") => StatusDisplay::Details,
                    other => return Err(bad_value(arg, other)),
                }
            }
            "--seconds" => {
                let value = args.next();
                let seconds = value
                    .and_then(|text| text.parse().ok())
                    .ok_or_else(|| bad_value(arg, value))?;
                options.seconds = Some(seconds);
            }
            _ => {
                return Err(AppError::InvalidInput(format!(
                    "unknown option {arg}\n{HELP}"
                )));
            }
        }
    }
    Ok(options)
}

fn bad_value(option: &str, value: Option<&str>) -> AppError {
    AppError::InvalidInput(format!(
        "{option} cannot be {}\n{HELP}",
        value.unwrap_or("empty")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(line: &str) -> AppResult<Options> {
        parse(
            &line
                .split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn options_are_read() -> AppResult<()> {
        let options = parsed("--type watching --display state --no-timer --seconds 5")?;
        assert_eq!(options.kind, ActivityType::Watching);
        assert_eq!(options.display, StatusDisplay::State);
        assert_eq!(
            (options.timer, options.seconds, options.tour),
            (false, Some(5), false)
        );
        assert!(parsed("--type sleeping").is_err());
        assert!(parsed("--seconds").is_err());
        assert!(parsed("--what").is_err());
        Ok(())
    }

    #[test]
    fn the_built_in_image_addresses_are_valid() -> AppResult<()> {
        assert_eq!(tour().len(), 6);
        card(ActivityType::Playing, StatusDisplay::Name, None).map(|_| ())
    }
}
