//! The only way from a scene to the outside. What is not in a [`View`] cannot be published.

use crate::{
    event::Millis,
    paths,
    settings::Settings,
    state::{Scene, Skin},
};

/// What the user has agreed to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub skin: Skin,
    pub project: Option<String>,
    /// Folder, file or both, relative to the project.
    pub place: Option<String>,
    /// Only when there is more than one.
    pub agents: Option<usize>,
    pub started_at: Option<Millis>,
    /// The public page of the project.
    pub repository: Option<String>,
}

/// `None` when nothing about this session may be shown. `profile` is the user's home folder: its name
/// is usually theirs, so it is never shown as a project.
pub fn filter(scene: &Scene, settings: &Settings, profile: Option<&str>) -> Option<View> {
    // Without a folder there is nothing to hold against the Stealth list.
    let home = scene.home.as_deref()?;
    if [Some(home), scene.cwd.as_deref(), scene.file.as_deref()]
        .into_iter()
        .flatten()
        .any(|path| settings.is_stealth(path))
    {
        return None;
    }
    let project = project(home, profile).filter(|_| settings.show_project);
    // Its address says the name too. That it leads to no hidden one was made sure before anybody asked.
    let repository = scene
        .repository
        .clone()
        .filter(|_| settings.project_button && project.is_some());
    Some(View {
        skin: scene.skin,
        project,
        place: place(scene, home, settings),
        agents: (settings.show_agents && scene.agents > 1).then_some(scene.agents),
        started_at: settings.show_timer.then_some(scene.started_at),
        repository,
    })
}

fn project(home: &str, profile: Option<&str>) -> Option<String> {
    let is_profile = profile
        .and_then(|profile| paths::below(profile, home))
        .is_some_and(|rest| rest.is_empty());
    match paths::parts(home).as_slice() {
        // A whole drive is no project either.
        [_, .., name] if !is_profile => Some((*name).to_owned()),
        _ => None,
    }
}

/// Only from inside the project: other paths say things about the PC.
fn place(scene: &Scene, home: &str, settings: &Settings) -> Option<String> {
    let mut folder = scene
        .cwd
        .as_deref()
        .and_then(|cwd| paths::below(home, cwd))
        .unwrap_or_default();
    let mut file = None;
    if let Some(mut inside) = scene
        .file
        .as_deref()
        .and_then(|file| paths::below(home, file))
    {
        file = inside.pop();
        folder = inside;
    }
    let mut shown = if settings.show_folder {
        folder
    } else {
        Vec::new()
    };
    shown.extend(file.filter(|_| settings.show_file));
    (!shown.is_empty()).then(|| shown.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(scene: &Scene, settings: &Settings) -> Option<View> {
        filter(scene, settings, Some(r"C:\Users\Me"))
    }

    fn scene(cwd: &str, file: Option<&str>) -> Scene {
        Scene {
            skin: Skin::Coding,
            home: Some(r"E:\Work\App".to_owned()),
            cwd: Some(cwd.to_owned()),
            file: file.map(str::to_owned),
            agents: 1,
            started_at: 5,
            repository: Some("https://github.com/me/app".to_owned()),
        }
    }

    fn all() -> Settings {
        Settings {
            show_folder: true,
            show_file: true,
            ..Settings::default()
        }
    }

    #[test]
    fn the_defaults_name_the_project_only() {
        let view = shown(
            &scene(r"E:\Work\App\src", Some(r"E:\Work\App\src\main.rs")),
            &Settings::default(),
        );
        let expected = View {
            skin: Skin::Coding,
            project: Some("App".to_owned()),
            place: None,
            agents: None,
            started_at: Some(5),
            repository: None,
        };
        assert_eq!(view, Some(expected));
    }

    #[test]
    fn everything_off_shows_nothing_but_the_skin() {
        let off = Settings {
            show_project: false,
            show_agents: false,
            show_timer: false,
            ..Settings::default()
        };
        let mut scene = scene(r"E:\Work\App", Some(r"E:\Work\App\x.rs"));
        scene.agents = 3;
        let expected = View {
            skin: Skin::Coding,
            project: None,
            place: None,
            agents: None,
            started_at: None,
            repository: None,
        };
        assert_eq!(shown(&scene, &off), Some(expected));
    }

    #[test]
    fn folder_and_file_are_separate_choices() {
        let place = |settings: &Settings, cwd: &str, file: Option<&str>| {
            shown(&scene(cwd, file), settings).and_then(|view| view.place)
        };
        let file = Some(r"e:\work\app\core\src\main.rs");
        assert_eq!(
            place(&all(), r"E:\Work\App", file).as_deref(),
            Some("core/src/main.rs")
        );
        assert_eq!(
            place(
                &Settings {
                    show_file: false,
                    ..all()
                },
                r"E:\Work\App",
                file
            )
            .as_deref(),
            Some("core/src")
        );
        assert_eq!(
            place(
                &Settings {
                    show_folder: false,
                    ..all()
                },
                r"E:\Work\App",
                file
            )
            .as_deref(),
            Some("main.rs")
        );
        assert_eq!(
            place(&all(), r"E:\Work\App\docs", None).as_deref(),
            Some("docs")
        );
        assert_eq!(place(&all(), r"E:\Work\App", None), None);
        assert_eq!(
            place(&all(), r"E:\Work\App", Some(r"C:\Users\Me\diary.txt")),
            None
        );
    }

    /// The address says the name of the project too.
    #[test]
    fn the_page_of_a_project_is_shown_only_with_its_name_and_only_if_wanted() {
        let page = |project_button, show_project, home: &str| {
            let settings = Settings {
                project_button,
                show_project,
                ..Settings::default()
            };
            let scene = Scene {
                home: Some(home.to_owned()),
                ..scene(home, None)
            };
            shown(&scene, &settings).and_then(|view| view.repository)
        };
        let app = r"E:\Work\App";
        assert_eq!(
            page(true, true, app).as_deref(),
            Some("https://github.com/me/app")
        );
        assert_eq!(page(false, true, app), None);
        assert_eq!(page(true, false, app), None);
        assert_eq!(page(true, true, r"C:\Users\Me"), None);
    }

    #[test]
    fn stealth_covers_every_path() {
        let stealth = |entry: &str| Settings {
            stealth: vec![entry.to_owned()],
            ..all()
        };
        let scene = scene(r"E:\Work\App\sub", Some(r"D:\Client\x.rs"));
        assert!(shown(&scene, &stealth("other")).is_some());
        for entry in ["app", r"E:\Work", r"E:\Work\App\sub", "client"] {
            assert_eq!(shown(&scene, &stealth(entry)), None, "{entry}");
        }
    }

    #[test]
    fn an_unknown_project_is_not_shown() {
        let unknown = Scene {
            home: None,
            ..scene(r"E:\x", None)
        };
        assert_eq!(shown(&unknown, &Settings::default()), None);
    }

    #[test]
    fn the_account_name_is_not_a_project() {
        for (home, project) in [
            (r"c:\users\me\", None),
            (r"C:\", None),
            (r"C:\Users\Me\app", Some("app")),
        ] {
            let scene = Scene {
                home: Some(home.to_owned()),
                ..scene(home, None)
            };
            let view = shown(&scene, &Settings::default());
            assert_eq!(
                view.map(|view| view.project),
                Some(project.map(str::to_owned)),
                "{home}"
            );
        }
    }
}
