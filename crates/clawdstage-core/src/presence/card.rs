//! The wording and the pictures.

use super::{gallery::Gallery, privacy::View};
use crate::{
    AppResult,
    discord::{Activity, Image, ImageUrl, StatusDisplay},
    event::Millis,
    identity,
    settings::Settings,
    state::Skin,
    verbs::{CustomVerbs, Verbs},
};

const GLYPH: char = '✻';

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// A change of skin is worth a reserved update, new words are not.
    pub skin: Skin,
    pub activity: Activity,
}

/// The words and pictures to choose from, and what was chosen last.
#[derive(Debug)]
pub struct Show {
    verbs: Verbs,
    gallery: Gallery,
}

impl Show {
    pub fn new(custom: CustomVerbs, seed: u64) -> Self {
        Self {
            verbs: Verbs::new(custom, seed),
            gallery: Gallery::new(seed.rotate_left(32)),
        }
    }
}

/// The first line says what happens and is what the member list shows; the second says where.
pub fn compose(view: View, settings: &Settings, show: &mut Show, now: Millis) -> AppResult<Card> {
    let label = label(view.skin);
    let picture = show.gallery.pick(view.skin, now);
    let details = if settings.show_verb {
        let words = show.verbs.pick(view.skin, picture.scene(), now);
        if view.skin.is_busy() {
            format!("{GLYPH} {words}…")
        } else {
            format!("{GLYPH} {words}")
        }
    } else {
        label.to_owned()
    };
    let agents = view.agents.map(|agents| format!("{agents} agents"));
    let state = [view.project, view.place, agents]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    Ok(Card {
        skin: view.skin,
        activity: Activity {
            kind: settings.activity_type,
            status_display: StatusDisplay::Details,
            details,
            state,
            large: Some(image(&picture.file(), label)?),
            small: badge(view.skin)
                .map(|(file, text)| image(file, text))
                .transpose()?,
            started_at: view.started_at,
        },
    })
}

const fn badge(skin: Skin) -> Option<(&'static str, &'static str)> {
    match skin {
        Skin::Swarm => Some(("team.gif", "A team at work")),
        Skin::Reporting => Some(("done.gif", "Done")),
        Skin::Waiting | Skin::Idle => None,
        _ => Some(("busy.gif", "Working")),
    }
}

fn image(file: &str, text: &str) -> AppResult<Image> {
    Ok(Image {
        url: ImageUrl::new(format!("{}/{file}", identity::ASSET_BASE_URL))?,
        text: text.to_owned(),
    })
}

const fn label(skin: Skin) -> &'static str {
    match skin {
        Skin::Thinking => "Thinking",
        Skin::Coding => "Editing code",
        Skin::Exploring => "Exploring",
        Skin::Terminal => "Running a command",
        Skin::Swarm => "Working as a team",
        Skin::Waiting => "Waiting for an answer",
        Skin::Reporting => "Done, reporting back",
        Skin::Idle => "Taking a break",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(skin: Skin) -> View {
        View {
            skin,
            project: Some("app".to_owned()),
            place: Some("src/x.rs".to_owned()),
            agents: Some(3),
            started_at: Some(1),
        }
    }

    #[test]
    fn two_lines() -> AppResult<()> {
        let mut show = Show::new(CustomVerbs::Replace(vec!["Moonwalking".to_owned()]), 1);
        let settings = Settings::default();
        let card = compose(view(Skin::Coding), &settings, &mut show, 1)?;
        assert_eq!(card.activity.details, "✻ Moonwalking…");
        assert_eq!(card.activity.state, "app · src/x.rs · 3 agents");
        assert!(card.activity.small.is_some());
        assert!(
            card.activity
                .large
                .is_some_and(|image| format!("{:?}", image.url).contains("/coding-"))
        );
        let waiting = compose(view(Skin::Waiting), &settings, &mut show, 1)?;
        assert_ne!(waiting.activity.details, "✻ Moonwalking…");
        assert!(waiting.activity.small.is_none());
        let plain = compose(
            view(Skin::Coding),
            &Settings {
                show_verb: false,
                ..settings
            },
            &mut show,
            1,
        )?;
        assert_eq!(plain.activity.details, "Editing code");
        Ok(())
    }
}
