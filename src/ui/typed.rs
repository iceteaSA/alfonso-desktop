//! Shortcuts on a sign or a digit, for every keyboard. Where a sign stands
//! differs from one to the next: `/` has a key of its own in the United States
//! and is Shift and 7 in Germany, and the French one types a digit only with
//! Shift. A shortcut on one goes by what was typed, not by the keys held.

use rune::{Key, KeyEvent, Mods, PhysicalKeyCode, Tx};

/// Text from a key that types rather than invokes a shortcut.
pub(crate) fn text(ev: &KeyEvent) -> Option<&str> {
    let Key::Text(text) = &ev.key else {
        return None;
    };
    let mods = ev.mods;
    let shortcut = mods.cmd || mods.ctrl;
    // Windows reports Alt Gr as Ctrl and Alt.
    let third = mods.alt
        && if cfg!(target_os = "macos") {
            !shortcut
        } else {
            mods.ctrl
        };
    (!mods.logo && (third || !shortcut && !mods.alt)).then_some(text)
}

/// The sign or digit that `ev` typed. Shift doesn't count against it, and
/// neither does the key that types a third sign (Alt Gr, or Option on a Mac).
/// None for a letter, which is another shortcut with Shift than without, and
/// for a key pressed with the shortcut key.
pub(crate) fn sign(ev: &KeyEvent) -> Option<&str> {
    text(ev).filter(|text| !text.chars().any(char::is_alphabetic))
}

/// The digit whose key `ev` pressed: the one it typed, or, on a keyboard where
/// that key alone types something else, the one on the key.
pub(crate) fn digit<'a>(ev: &'a KeyEvent, tx: &Tx) -> Option<&'a str> {
    if let Some(typed) = sign(ev).filter(|typed| is_digit(typed)) {
        return Some(typed);
    }
    let plain = ev.mods == Mods::default() && matches!(ev.key, Key::Text(_));
    plain.then(|| on_the_key(tx)).flatten()
}

/// [`digit`] with the platform's shortcut key held, and only that.
pub(crate) fn command_digit(ev: &KeyEvent, tx: &Tx) -> Option<char> {
    match ev.key {
        Key::Command(typed) if typed.is_ascii_digit() => Some(typed),
        Key::Command(_) if !ev.mods.shift && !ev.mods.alt => on_the_key(tx)?.chars().next(),
        _ => None,
    }
}

fn is_digit(typed: &str) -> bool {
    typed.len() == 1 && typed.as_bytes()[0].is_ascii_digit()
}

/// The digit in the place of the key pressed, as every keyboard with digits
/// over the letters has it.
fn on_the_key(tx: &Tx) -> Option<&'static str> {
    use PhysicalKeyCode as Place;
    Some(match tx.physical_key()? {
        Place::Digit0 => "0",
        Place::Digit1 => "1",
        Place::Digit2 => "2",
        Place::Digit3 => "3",
        Place::Digit4 => "4",
        Place::Digit5 => "5",
        Place::Digit6 => "6",
        Place::Digit7 => "7",
        Place::Digit8 => "8",
        Place::Digit9 => "9",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use rune::{PhysicalInput, Runtime};

    use super::*;
    use crate::holder::pane_key;
    use crate::screen_tests::{settle, window_of};
    use crate::state::{App, FIRST};
    use crate::views::Component;

    /// A window at the scene `name`, with the keyboard on the pane that shows
    /// `component`.
    fn at(scenes: &[crate::Scene], name: &str, component: Component) -> Runtime<App> {
        let (_, show) = scenes.iter().find(|(scene, _)| *scene == name).unwrap();
        let mut rt = window_of((1400., 900.));
        rt.update(|s, _| show(s));
        settle(&mut rt, 4);
        let panes = rt.state.view_of(FIRST).root.panes();
        let (pane, _) = panes.iter().find(|(_, shown)| *shown == component).unwrap();
        let key = pane_key(*pane);
        rt.update(move |_, tx| tx.focus(key, false));
        settle(&mut rt, 2);
        rt
    }

    /// Presses the key in the place of `at`, which types `key` with `mods`.
    fn press(rt: &mut Runtime<App>, place: PhysicalKeyCode, key: Key, mods: Mods) {
        let input = |pressed| PhysicalInput::Key {
            key: place,
            mods,
            text: None,
            consumed_mods: Mods::default(),
            pressed,
            repeat: false,
        };
        let event = KeyEvent { key, mods };
        rt.physical_key_input(input(true), event.clone(), None);
        rt.physical_key_input(input(false), event, None);
        settle(rt, 3);
    }

    const SHIFT: Mods = Mods {
        shift: true,
        cmd: false,
        alt: false,
        ctrl: false,
        logo: false,
    };

    /// On a German keyboard `/` is Shift and 7.
    #[test]
    fn a_slash_typed_with_shift_reaches_the_search_of_every_place_that_names_it() {
        for (scenes, name, component) in [
            (crate::SCENES, "flows", Component::Flows),
            (crate::SCENES, "projects-cards", Component::Projects),
            (
                crate::panes::catalog::connection_scenes::SCENES,
                "catalog-ok",
                Component::Catalog,
            ),
            (
                crate::panes::sign_ins::scenes::SCENES,
                "01-rest",
                Component::SignIns,
            ),
        ] {
            let mut rt = at(scenes, name, component);
            let typing = |rt: &Runtime<App>| {
                let drawn = rt.elements();
                drawn.iter().any(|e| e.focused && e.edit_range.is_some())
            };
            assert!(!typing(&rt), "{name}");
            press(
                &mut rt,
                PhysicalKeyCode::Digit7,
                Key::Text("/".into()),
                SHIFT,
            );
            assert!(typing(&rt), "{name}: the search field has the keyboard");
        }
    }

    /// On a French keyboard the keys of the digits type signs and letters
    /// without Shift.
    #[test]
    fn a_digit_counts_by_its_key_where_it_takes_shift() {
        use alfonso_core::analytics::{Shortcut, shortcut};

        let Some(Shortcut::Tab(second)) = shortcut("2") else {
            panic!("2 is a tab's number");
        };
        for (key, mods) in [("\u{e9}", Mods::default()), ("2", SHIFT)] {
            let mut rt = at(crate::SCENES, "analytics", Component::Analytics);
            assert_ne!(rt.state.data.analytics.tab, second);
            let key = Key::Text(key.into());
            press(&mut rt, PhysicalKeyCode::Digit2, key, mods);
            assert_eq!(rt.state.data.analytics.tab, second, "{mods:?}");
        }

        let mut rt = window_of((1400., 900.));
        let shortcut = Mods {
            cmd: true,
            ctrl: !cfg!(target_os = "macos"),
            ..Mods::default()
        };
        let mut went_to = |place, typed| {
            press(&mut rt, place, Key::Command(typed), shortcut);
            rt.state.windows.first().focus.to_string()
        };
        let second = went_to(PhysicalKeyCode::Digit2, '2');
        let first = went_to(PhysicalKeyCode::Digit1, '&');
        assert_ne!(first, second);
        assert_eq!(went_to(PhysicalKeyCode::Digit2, '"'), second);
        assert_eq!(went_to(PhysicalKeyCode::Digit1, '1'), first);
    }

    #[test]
    fn a_sign_counts_with_the_keys_that_type_it_and_not_as_a_shortcut() {
        let typed = |text: &str, change: fn(&mut Mods)| {
            let mut mods = Mods::default();
            change(&mut mods);
            let key = Key::Text(text.into());
            sign(&KeyEvent { key, mods }).map(str::to_owned)
        };
        let slash = Some("/".to_owned());
        assert_eq!(typed("/", |_| ()), slash);
        assert_eq!(typed("/", |mods| mods.shift = true), slash);
        // The key for a third sign, as each system reports it.
        let bracket = |mods: &mut Mods| {
            mods.alt = true;
            if !cfg!(target_os = "macos") {
                mods.ctrl = true;
                mods.cmd = true;
            }
        };
        assert_eq!(typed("[", bracket), Some("[".to_owned()));
        assert_eq!(typed("/", |mods| mods.cmd = true), None);
        assert_eq!(typed("/", |mods| mods.logo = true), None);
        if !cfg!(target_os = "macos") {
            assert_eq!(typed("/", |mods| mods.alt = true), None, "a menu's key");
        }
        for letter in ["r", "R", "\u{f6}"] {
            assert_eq!(typed(letter, |mods| mods.shift = true), None, "{letter}");
            assert_eq!(typed(letter, |_| ()), None, "{letter}");
        }
    }
}
