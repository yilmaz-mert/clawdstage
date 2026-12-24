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
}

/// `None` when nothing about this session may be shown.
pub fn filter(scene: &Scene, settings: &Settings) -> Option<View> {
    // Without a folder there is nothing to hold against the Stealth list.
    let home = scene.home.as_deref()?;
    if [Some(home), scene.cwd.as_deref(), scene.file.as_deref()]
        .into_iter()
        .flatten()
        .any(|path| settings.is_stealth(path))
    {
        return None;
    }
    Some(View {
        skin: scene.skin,
        project: settings
            .show_project
            .then(|| paths::parts(home).last().map(|name| (*name).to_owned()))
            .flatten(),
        place: place(scene, home, settings),
        agents: (settings.show_agents && scene.agents > 1).then_some(scene.agents),
        started_at: settings.show_timer.then_some(scene.started_at),
    })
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

    fn scene(cwd: &str, file: Option<&str>) -> Scene {
        Scene {
            skin: Skin::Coding,
            home: Some(r"E:\Work\App".to_owned()),
            cwd: Some(cwd.to_owned()),
            file: file.map(str::to_owned),
            agents: 1,
            started_at: 5,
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
        let view = filter(
            &scene(r"E:\Work\App\src", Some(r"E:\Work\App\src\main.rs")),
            &Settings::default(),
        );
        let expected = View {
            skin: Skin::Coding,
            project: Some("App".to_owned()),
            place: None,
            agents: None,
            started_at: Some(5),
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
        };
        assert_eq!(filter(&scene, &off), Some(expected));
    }

    #[test]
    fn folder_and_file_are_separate_choices() {
        let place = |settings: &Settings, cwd: &str, file: Option<&str>| {
            filter(&scene(cwd, file), settings).and_then(|view| view.place)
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

    #[test]
    fn stealth_covers_every_path() {
        let stealth = |entry: &str| Settings {
            stealth: vec![entry.to_owned()],
            ..all()
        };
        let scene = scene(r"E:\Work\App\sub", Some(r"D:\Client\x.rs"));
        assert!(filter(&scene, &stealth("other")).is_some());
        for entry in ["app", r"E:\Work", r"E:\Work\App\sub", "client"] {
            assert_eq!(filter(&scene, &stealth(entry)), None, "{entry}");
        }
    }

    #[test]
    fn an_unknown_project_is_not_shown() {
        let unknown = Scene {
            home: None,
            ..scene(r"E:\x", None)
        };
        assert_eq!(filter(&unknown, &Settings::default()), None);
    }
}
