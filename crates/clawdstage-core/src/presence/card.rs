//! The wording and the pictures.

use super::{gallery::Gallery, privacy::View};
use crate::{
    AppResult,
    discord::{Activity, Button, Image, ImageUrl, StatusDisplay},
    event::Millis,
    identity,
    settings::Settings,
    state::Skin,
    verbs::{CustomVerbs, Verbs},
};

/// As much of a line as Discord shows next to the picture. The letters differ in width, so it is an estimate.
const LINE: usize = 36;

const BETWEEN: &str = " · ";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// A change of skin is worth a reserved update, new words are not.
    pub skin: Skin,
    pub activity: Activity,
    /// How often the user has taken something back from the cards. A card with a new number replaces one
    /// that says more than it may.
    pub taken_back: u32,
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

    pub fn renew(&mut self) {
        self.gallery.renew();
    }
}

/// The first line says what happens and is what the member list shows; the second says where.
pub fn compose(view: View, settings: &Settings, show: &mut Show, now: Millis) -> AppResult<Card> {
    let label = label(view.skin);
    let picture = show.gallery.pick(view.skin, now);
    let details = if settings.show_verb {
        let words = show.verbs.pick(view.skin, picture.scene(), now).to_owned();
        let star = show.verbs.star();
        if view.skin.is_busy() {
            format!("{words}… {star}")
        } else {
            format!("{words} {star}")
        }
    } else {
        label.to_owned()
    };
    let page = view
        .project
        .as_deref()
        .zip(view.repository.as_deref())
        .and_then(|(name, url)| Button::to_project(name, url));
    let agents = view.agents.map(|agents| format!("{agents} agents"));
    let taken: usize = [&view.project, &agents]
        .into_iter()
        .flatten()
        .map(|part| part.chars().count() + BETWEEN.chars().count())
        .sum();
    let place = view
        .place
        .map(|place| shorten(&place, LINE.saturating_sub(taken)));
    let state = [view.project, place, agents]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(BETWEEN);
    Ok(Card {
        skin: view.skin,
        activity: Activity {
            kind: settings.activity_type,
            status_display: StatusDisplay::Details,
            details,
            state,
            large: Some(image(&picture.file(), label)?),
            started_at: view.started_at,
            buttons: settings.buttons(page),
        },
        taken_back: 0,
    })
}

/// Leaves out the first folders until the path fits, but never its last part.
fn shorten(place: &str, room: usize) -> String {
    let mut short = place.to_owned();
    let mut rest = place;
    while short.chars().count() > room
        && let Some((_, inner)) = rest.split_once('/')
    {
        rest = inner;
        short = if rest.contains('/') {
            format!("…/{rest}")
        } else {
            rest.to_owned()
        };
    }
    short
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
    use serde_json::json;

    use super::*;
    use crate::{presence::filter, state::Scene};

    fn view(skin: Skin) -> View {
        View {
            skin,
            project: Some("app".to_owned()),
            place: Some("src/x.rs".to_owned()),
            agents: Some(3),
            started_at: Some(1),
            repository: None,
        }
    }

    #[test]
    fn two_lines() -> AppResult<()> {
        let mut show = Show::new(CustomVerbs::Replace(vec!["Moonwalking".to_owned()]), 1);
        let settings = Settings::default();
        let card = compose(view(Skin::Coding), &settings, &mut show, 1)?;
        // Behind the words, or they would not line up with the name above and the project below.
        let star = card.activity.details.strip_prefix("Moonwalking… ");
        assert!(star.is_some_and(|star| star.chars().count() == 1));
        assert_eq!(card.activity.state, "app · src/x.rs · 3 agents");
        assert!(
            card.activity
                .large
                .is_some_and(|image| format!("{:?}", image.url).contains("/coding-"))
        );
        let waiting = compose(view(Skin::Waiting), &settings, &mut show, 1)?;
        assert!(!waiting.activity.details.starts_with("Moonwalking"));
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

    #[test]
    fn the_buttons_are_on_every_card_but_never_without_one() -> AppResult<()> {
        let mut show = Show::new(CustomVerbs::None, 1);
        let scene = |skin| Scene {
            skin,
            home: Some(r"E:\Work\Client".to_owned()),
            cwd: None,
            file: None,
            agents: 1,
            started_at: 1,
            repository: Some("https://github.com/me/client".to_owned()),
        };
        let settings = Settings::default().with(serde_json::from_str(
            r#"{"clawdstageButton":true,"customButton":true,"customButtonLabel":"GitHub","customButtonUrl":"https://github.com/me"}"#,
        )?)?;
        for skin in Skin::ALL {
            let view = filter(&scene(skin), &settings, None);
            let Some(view) = view else {
                return Err(crate::AppError::InvalidInput(format!("{skin:?} is hidden")));
            };
            let card = serde_json::to_value(compose(view, &settings, &mut show, 1)?.activity)?;
            assert_eq!(
                card["buttons"],
                json!([
                    { "label": "ClawdStage", "url": "https://github.com/yilmaz-mert/clawdstage" },
                    { "label": "GitHub", "url": "https://github.com/me" },
                ])
            );
        }
        let project = settings.with(serde_json::from_str(r#"{"projectButton":true}"#)?)?;
        let card = filter(&scene(Skin::Coding), &project, None)
            .map(|view| compose(view, &project, &mut show, 1))
            .transpose()?;
        assert_eq!(
            serde_json::to_value(card.map(|card| card.activity))?["buttons"][1],
            json!({ "label": "Client", "url": "https://github.com/me/client" })
        );
        let mut hidden = project;
        hidden.hide("client")?;
        assert_eq!(filter(&scene(Skin::Coding), &hidden, None), None);

        let plain = compose(view(Skin::Coding), &Settings::default(), &mut show, 1)?;
        assert_eq!(serde_json::to_value(plain.activity)?.get("buttons"), None);
        Ok(())
    }

    /// Discord cuts the end of a long line off, and there stands what matters most.
    #[test]
    fn a_long_path_loses_its_first_folders() -> AppResult<()> {
        let mut show = Show::new(CustomVerbs::None, 1);
        for (project, place, agents, state) in [
            (
                "clawdstage",
                "crates/clawdstage/icons/clawd.ico",
                None,
                "clawdstage · …/icons/clawd.ico",
            ),
            (
                "clawdstage",
                "crates/clawdstage-core/src/presence/publisher.rs",
                None,
                "clawdstage · …/presence/publisher.rs",
            ),
            (
                "clawdstage",
                "crates/clawdstage/icons/clawd.ico",
                Some(3),
                "clawdstage · clawd.ico · 3 agents",
            ),
            (
                "a-project-with-a-very-long-name",
                "src/lib.rs",
                None,
                "a-project-with-a-very-long-name · lib.rs",
            ),
            ("app", "src/x.rs", None, "app · src/x.rs"),
        ] {
            let view = View {
                project: Some(project.to_owned()),
                place: Some(place.to_owned()),
                agents,
                ..view(Skin::Coding)
            };
            let card = compose(view, &Settings::default(), &mut show, 1)?;
            assert_eq!(card.activity.state, state);
        }
        Ok(())
    }
}
