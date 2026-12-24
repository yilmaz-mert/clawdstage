//! The wording and the pictures.

use super::privacy::View;
use crate::{
    AppResult,
    discord::{Activity, Image, ImageUrl, StatusDisplay},
    event::Millis,
    identity,
    settings::Settings,
    state::Skin,
    verbs::Verbs,
};

const GLYPH: char = '✻';

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// A change of skin is worth a reserved update, new words are not.
    pub skin: Skin,
    pub activity: Activity,
}

/// The first line says what happens and is what the member list shows; the second says where.
pub fn compose(view: View, settings: &Settings, verbs: &mut Verbs, now: Millis) -> AppResult<Card> {
    let label = label(view.skin);
    let busy = !matches!(view.skin, Skin::Waiting | Skin::Reporting | Skin::Idle);
    let details = if busy && settings.show_verb {
        format!("{GLYPH} {}…", verbs.pick(view.skin, now))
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
            large: Some(image("hatching.gif", label)?),
            small: if busy {
                Some(image("busy.gif", "Working")?)
            } else {
                None
            },
            started_at: view.started_at,
        },
    })
}

/// Every skin still shares the two test animations; the seven real ones come in phase 2.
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
    use crate::verbs::CustomVerbs;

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
        let mut verbs = Verbs::new(CustomVerbs::Replace(vec!["Moonwalking".to_owned()]), 1);
        let settings = Settings::default();
        let card = compose(view(Skin::Coding), &settings, &mut verbs, 1)?;
        assert_eq!(card.activity.details, "✻ Moonwalking…");
        assert_eq!(card.activity.state, "app · src/x.rs · 3 agents");
        assert!(card.activity.small.is_some());
        let waiting = compose(view(Skin::Waiting), &settings, &mut verbs, 1)?;
        assert_eq!(waiting.activity.details, "Waiting for an answer");
        assert!(waiting.activity.small.is_none());
        let plain = compose(
            view(Skin::Coding),
            &Settings {
                show_verb: false,
                ..settings
            },
            &mut verbs,
            1,
        )?;
        assert_eq!(plain.activity.details, "Editing code");
        Ok(())
    }
}
