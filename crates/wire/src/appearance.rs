//! The choice held in the window's local appearance file.

use std::{io, path::Path};

use serde::{Deserialize, Deserializer, Serialize};

pub const FILE: &str = "appearance.json";

/// A saved choice; its colours are supplied by the app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    #[default]
    Ink,
    Blue,
    Violet,
}

impl Accent {
    /// Reads the word used in the file and in sample captures.
    pub fn from_word(word: &str) -> Option<Self> {
        match word {
            "ink" => Some(Self::Ink),
            "blue" => Some(Self::Blue),
            "violet" => Some(Self::Violet),
            _ => None,
        }
    }
}

/// A saved theme; its colours are supplied by the app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Light,
    Warm,
    Dark,
}

impl Theme {
    /// Reads the word stored in the appearance file.
    pub fn from_word(word: &str) -> Option<Self> {
        match word {
            "light" => Some(Self::Light),
            "warm" => Some(Self::Warm),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }
}

/// The app icon a person can pick: Automatic, or one color behind Alfonso
/// that stays the same with light and dark icons. The app supplies the
/// pictures. `assets/icon/colors/colors.json` names the colors and their
/// order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AppIcon {
    /// Butter, and Night where the system shows dark icons.
    #[default]
    Automatic,
    Cream,
    Sand,
    Butter,
    Yellow,
    Peach,
    Coral,
    Pink,
    Lilac,
    Sky,
    Mint,
    Lime,
    Grey,
    Sunrise,
    Dawn,
    Lagoon,
    Night,
    Black,
    Plum,
}

impl AppIcon {
    /// Every pick, in the order Settings offers them.
    pub const ALL: [Self; 19] = [
        Self::Automatic,
        Self::Cream,
        Self::Sand,
        Self::Butter,
        Self::Yellow,
        Self::Peach,
        Self::Coral,
        Self::Pink,
        Self::Lilac,
        Self::Sky,
        Self::Mint,
        Self::Lime,
        Self::Grey,
        Self::Sunrise,
        Self::Dawn,
        Self::Lagoon,
        Self::Night,
        Self::Black,
        Self::Plum,
    ];

    /// The word the file keeps: `automatic`, or the color's id.
    pub fn word(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::Cream => "cream",
            Self::Sand => "sand",
            Self::Butter => "butter",
            Self::Yellow => "yellow",
            Self::Peach => "peach",
            Self::Coral => "coral",
            Self::Pink => "pink",
            Self::Lilac => "lilac",
            Self::Sky => "sky",
            Self::Mint => "mint",
            Self::Lime => "lime",
            Self::Grey => "grey",
            Self::Sunrise => "sunrise",
            Self::Dawn => "dawn",
            Self::Lagoon => "lagoon",
            Self::Night => "night",
            Self::Black => "black",
            Self::Plum => "plum",
        }
    }

    /// Reads the word used in the file.
    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|icon| icon.word() == word)
    }
}

/// The app icon as the file holds it. The word is kept as it was read, so a
/// color only another version of the app knows is still in the file after a
/// change of theme or accent here. Only the next pick of an icon replaces
/// it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SavedIcon(String);

impl SavedIcon {
    /// The pick the word stands for; Automatic for a word this app doesn't
    /// know.
    pub fn pick(&self) -> AppIcon {
        AppIcon::from_word(&self.0).unwrap_or_default()
    }
}

impl From<AppIcon> for SavedIcon {
    fn from(icon: AppIcon) -> Self {
        Self(icon.word().to_owned())
    }
}

impl Default for SavedIcon {
    fn default() -> Self {
        AppIcon::default().into()
    }
}

/// A member the file holds that this app doesn't know is skipped, not an
/// error. Earlier versions saved the look of the button that jumps to a
/// conversation's newest message as `newest_button`; that choice is gone,
/// so such a file opens with its other choices, and the next save leaves
/// the member out.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Appearance {
    #[serde(default, deserialize_with = "saved_theme")]
    pub theme: Theme,
    #[serde(default, deserialize_with = "saved_accent")]
    pub accent: Accent,
    #[serde(default, deserialize_with = "saved_icon")]
    pub icon: SavedIcon,
}

fn saved_theme<'de, D: Deserializer<'de>>(decoder: D) -> Result<Theme, D::Error> {
    let word = String::deserialize(decoder)?;
    Ok(Theme::from_word(&word).unwrap_or_else(|| {
        crate::log_line!("appearance: unknown theme {word:?}; using Light");
        Theme::Light
    }))
}

fn saved_accent<'de, D: Deserializer<'de>>(decoder: D) -> Result<Accent, D::Error> {
    let word = String::deserialize(decoder)?;
    if let Some(accent) = Accent::from_word(&word) {
        Ok(accent)
    } else {
        // A choice written by a newer app must not prevent this one opening.
        crate::log_line!("appearance: unknown accent {word:?}; using Ink");
        Ok(Accent::Ink)
    }
}

fn saved_icon<'de, D: Deserializer<'de>>(decoder: D) -> Result<SavedIcon, D::Error> {
    let word = String::deserialize(decoder)?;
    if AppIcon::from_word(&word).is_none() {
        crate::log_line!("appearance: unknown app icon {word:?}; using Automatic");
    }
    Ok(SavedIcon(word))
}

impl Appearance {
    /// Reads the app's choices from its own file. Missing or unreadable uses
    /// Light, Ink and the Automatic icon.
    pub fn read(path: &Path) -> Self {
        match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                crate::log_line!("could not read {}: {error}", path.display());
                Self::default()
            }),
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    crate::log_line!("could not open {}: {error}", path.display());
                }
                Self::default()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearance_file_uses_lowercase_words() {
        for (word, accent) in [
            ("ink", Accent::Ink),
            ("blue", Accent::Blue),
            ("violet", Accent::Violet),
        ] {
            for (theme_word, theme) in [
                ("light", Theme::Light),
                ("warm", Theme::Warm),
                ("dark", Theme::Dark),
            ] {
                let bytes =
                    format!(r#"{{"theme":"{theme_word}","accent":"{word}","icon":"automatic"}}"#);
                let expected = Appearance {
                    theme,
                    accent,
                    icon: SavedIcon::default(),
                };
                assert_eq!(
                    serde_json::from_str::<Appearance>(&bytes).unwrap(),
                    expected
                );
                assert_eq!(serde_json::to_string(&expected).unwrap(), bytes);
            }
        }
    }

    /// The bytes earlier versions wrote, with the Newest button's look that
    /// was once a choice: the look is skipped, the rest is kept, and writing
    /// the choices back leaves it out.
    #[test]
    fn a_file_with_the_retired_newest_button_look_keeps_its_theme_and_accent() {
        for (bytes, expected) in [
            (
                r#"{"theme":"warm","accent":"violet","newest_button":"pill"}"#,
                Appearance {
                    theme: Theme::Warm,
                    accent: Accent::Violet,
                    ..Appearance::default()
                },
            ),
            (
                r#"{"theme":"light","accent":"blue","newest_button":"arrow"}"#,
                Appearance {
                    theme: Theme::Light,
                    accent: Accent::Blue,
                    ..Appearance::default()
                },
            ),
        ] {
            let decoded = serde_json::from_str::<Appearance>(bytes);
            assert_eq!(decoded.ok().as_ref(), Some(&expected), "{bytes}");
            assert!(
                !serde_json::to_string(&expected)
                    .unwrap()
                    .contains("newest_button")
            );
        }
    }

    #[test]
    fn an_unknown_or_missing_appearance_theme_keeps_the_saved_accent() {
        for bytes in [
            r#"{"theme":"future","accent":"violet"}"#,
            r#"{"accent":"violet"}"#,
        ] {
            let appearance = serde_json::from_str::<Appearance>(bytes).unwrap();
            assert_eq!(appearance.theme, Theme::Light);
            assert_eq!(appearance.accent, Accent::Violet);
        }
    }

    #[test]
    fn a_missing_appearance_accent_keeps_the_saved_theme() {
        let appearance = serde_json::from_str::<Appearance>(r#"{"theme":"warm"}"#).unwrap();
        assert_eq!(appearance.theme, Theme::Warm);
        assert_eq!(appearance.accent, Accent::Ink);
    }

    #[test]
    fn unknown_appearance_accent_decodes_as_ink_not_an_error() {
        let decoded = serde_json::from_str::<Appearance>(r#"{"accent":"a-future-accent"}"#);
        assert_eq!(
            decoded.ok(),
            Some(Appearance::default()),
            "an unknown accent word must decode as Ink"
        );
    }

    /// The icon colors' ids in `colors.json`, in their order.
    #[test]
    fn the_app_icons_are_automatic_and_match_colors_json_in_order() {
        let list: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/icon/colors/colors.json"
        )))
        .unwrap();
        let ids: Vec<_> = list["colors"]
            .as_array()
            .unwrap()
            .iter()
            .map(|color| color["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids.len(), 18);
        let words = AppIcon::ALL.map(AppIcon::word);
        assert_eq!(words[0], "automatic");
        assert_eq!(words[1..], ids);
        for icon in AppIcon::ALL {
            assert_eq!(AppIcon::from_word(icon.word()), Some(icon));
        }
    }

    #[test]
    fn the_appearance_file_keeps_the_picked_icon_by_its_id() {
        for icon in AppIcon::ALL {
            let bytes = format!(
                r#"{{"theme":"light","accent":"ink","icon":"{}"}}"#,
                icon.word()
            );
            let read = serde_json::from_str::<Appearance>(&bytes).unwrap();
            assert_eq!(read.icon.pick(), icon);
            let picked = Appearance {
                icon: icon.into(),
                ..Appearance::default()
            };
            assert_eq!(serde_json::to_string(&picked).unwrap(), bytes);
        }
        let without = serde_json::from_str::<Appearance>(r#"{"accent":"violet"}"#).unwrap();
        assert_eq!(without.icon.pick(), AppIcon::Automatic);
    }

    #[test]
    fn an_unknown_app_icon_reads_as_automatic_and_its_word_is_written_back() {
        let bytes = r#"{"theme":"warm","accent":"violet","icon":"tangerine"}"#;
        let read = serde_json::from_str::<Appearance>(bytes).unwrap();
        assert_eq!(read.icon.pick(), AppIcon::Automatic);
        assert_eq!((read.theme, read.accent), (Theme::Warm, Accent::Violet));
        assert_eq!(serde_json::to_string(&read).unwrap(), bytes);
        assert_ne!(
            read.icon,
            SavedIcon::from(AppIcon::Automatic),
            "picking Automatic over it is a change, so the pick is saved"
        );
    }

    #[test]
    fn missing_or_unreadable_appearance_file_uses_light_and_ink() {
        let dir =
            std::env::temp_dir().join(format!("alfonso-appearance-read-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE);
        assert_eq!(Appearance::read(&path), Appearance::default());
        std::fs::create_dir(&path).unwrap();
        assert_eq!(Appearance::read(&path), Appearance::default());
        std::fs::remove_dir(&path).unwrap();
        std::fs::write(&path, b"not JSON").unwrap();
        assert_eq!(Appearance::read(&path), Appearance::default());
        std::fs::write(
            &path,
            br#"{"theme":"warm","accent":"blue","newest_button":"arrow"}"#,
        )
        .unwrap();
        assert_eq!(
            Appearance::read(&path),
            Appearance {
                theme: Theme::Warm,
                accent: Accent::Blue,
                ..Appearance::default()
            }
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
