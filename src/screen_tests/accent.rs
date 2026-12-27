use rune::{Color, Runtime};

use super::{rect_of, settle, window_of};
use crate::palette::{Accent, Palette, Srgb, Theme};
use crate::state::App;

pub(super) fn show(rt: &mut Runtime<App>, name: &str, accent: Accent) {
    let (_, scene) = crate::SCENES
        .iter()
        .find(|(scene, _)| *scene == name)
        .unwrap_or_else(|| panic!("no scene {name}"));
    rt.update(|s, _| {
        s.pick_accent(accent);
        scene(s);
    });
    settle(rt, 8);
}

pub(super) fn outline_painted(rt: &Runtime<App>, rect: [f32; 4], colour: Color) -> bool {
    let painted = if rt.srgb_blend() {
        colour.premul_srgb(1.)
    } else {
        colour.premul(1.)
    };
    rt.instances.iter().any(|draw| {
        draw.fill == [0.; 4]
            && draw.rect[0] >= rect[0] - 8.
            && draw.rect[0] + draw.rect[2] <= rect[0] + rect[2] + 8.
            && (draw.rect[1] - rect[1]).abs() < 9.
            && draw
                .border
                .iter()
                .zip(painted)
                .all(|(a, b)| (a - b).abs() < 0.0005)
    })
}

fn fill(rt: &Runtime<App>, key: &str) -> Color {
    rt.elements()
        .into_iter()
        .find(|el| el.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("missing {key}"))
        .fill
}

fn scene(name: &str, accent: Accent) -> Runtime<App> {
    let mut rt = window_of((1400., 1000.));
    show(&mut rt, name, accent);
    rt
}

#[test]
fn scenes_put_accent_on_choices_rings_buttons_and_links_but_not_status() {
    let ink = Palette::of(&Theme::DEFAULT_LIGHT);
    for (accent, hex) in [(Accent::Blue, 0x2563eb), (Accent::Violet, 0x7c3aed)] {
        let hue = Srgb::rgb(hex).color();
        let rt = scene("chat-ring-message", accent);
        let ringed = rt
            .state
            .chat_reader(crate::state::FIRST, 2, &rt.state.windows.first().focus)
            .unwrap()
            .ringed()
            .unwrap();
        let bounds = rect_of(&rt, ringed).expect("the reached chat row is drawn");
        assert!(
            outline_painted(&rt, bounds, hue),
            "{accent:?}: chat ring did not use the accent on {ringed}"
        );

        // A pane that follows the technical level picks no slider stop, so
        // this scene picks one: its knob and the track up to it take the accent.
        let rt = scene("chat-detail-advanced", accent);
        let detail = rt.elements();
        assert!(
            detail
                .iter()
                .any(|el| el.path.contains("/chat-detail-panel/")
                    && el.role == "radio"
                    && el.border_color == Some(hue)),
            "{accent:?}: slider knob did not use the accent"
        );
        assert!(
            detail
                .iter()
                .any(|el| el.path.contains("/chat-detail-Levels/")
                    && el.fill == hue
                    && el.rect[3] == 2.),
            "{accent:?}: filled slider track did not use the accent"
        );

        // An ask's choices take the ask's own peach and orange, the same
        // under every accent, as the phone draws them.
        let rt = scene("askdlg-form", accent);
        let picked = rt
            .elements()
            .into_iter()
            .find(|el| {
                el.key
                    .as_deref()
                    .is_some_and(|key| key.starts_with("choice-"))
                    && el.fill == rt.state.palette.ask_wash
            })
            .expect("the form draws a picked option in the ask's wash");
        assert!(
            rt.elements().iter().any(|el| el.path.starts_with(&picked.path)
                && el.fill == rt.state.palette.ask_mark),
            "{accent:?}: picked radio did not use the ask's mark"
        );
        assert_eq!(
            fill(&rt, "send-answers"),
            rt.state.palette.main_fill,
            "{accent:?}: form button fill"
        );

        let rt = scene("model-picked", accent);
        let wash = rt.state.palette.picked_wash;
        assert_ne!(wash, ink.picked_wash, "{accent:?}: the accent's own wash");
        assert!(
            rt.elements().iter().any(|el| el
                .key
                .as_deref()
                .is_some_and(|key| key.starts_with("model-choice-"))
                && el.fill == wash),
            "{accent:?}: picked model row"
        );
        assert_eq!(
            fill(&rt, "change-model"),
            rt.state.palette.main_fill,
            "{accent:?}: model button fill"
        );

        let rt = scene("artifact-filtered", accent);
        let filter = rt
            .elements()
            .into_iter()
            .find(|el| {
                el.key
                    .as_deref()
                    .is_some_and(|key| key.starts_with("artifacts-") && key.ends_with("-filter"))
            })
            .expect("the applied filter is drawn");
        assert_eq!(
            filter.border_color,
            Some(rt.state.palette.active_filter_rule),
            "{accent:?}: active filter edge"
        );
        assert_ne!(filter.border_color, Some(ink.active_filter_rule));

        let rt = scene("settings-appearance", accent);
        let radio_group = rt.elements();
        let group = radio_group
            .iter()
            .find(|el| el.key.as_deref() == Some("accent-choices"))
            .expect("Accent radio group");
        assert_eq!(
            (group.role, group.label.as_deref()),
            ("radiogroup", Some("Accent"))
        );
        let selected = radio_group
            .iter()
            .filter(|el| {
                el.path.starts_with(&group.path)
                    && el.role == "radio"
                    && el.fill == rt.state.palette.sheet_3
            })
            .collect::<Vec<_>>();
        assert_eq!(selected.len(), 1, "{accent:?}: one accent chip is picked");
        let option = selected[0];
        assert_eq!(
            option.label.as_deref(),
            Some(alfonso_core::panes::settings::accent_name(accent))
        );
        assert_eq!(
            option.border_color,
            Some(rt.state.palette.picked_rule),
            "{accent:?}: Appearance chip edge"
        );
        assert!(
            radio_group
                .iter()
                .any(|el| el.path.starts_with(&option.path) && el.fill == hue && el.radius == 7.),
            "{accent:?}: Appearance swatch hue"
        );

        let rt = scene("changes-card", accent);
        assert!(
            rt.elements()
                .iter()
                .any(|el| el.role == "link" && el.text_color == Some(rt.state.palette.link_ink)),
            "{accent:?}: the change link did not use the accent"
        );

        let mut rt = scene("chat-ring-ask", accent);
        rt.update(|s, _| {
            use crate::chat::{
                items::{AskCard, Item},
                levels::Level,
                pane::Chat,
            };
            let agent = s.windows.first().focus.clone();
            let waiting = Item::Ask(AskCard {
                id: "waiting".into(),
                opens: None,
                question: "Which route should I use?".into(),
                wake_words: None,
                stub: false,
                count: None,
                answers: Vec::new(),
                open: Some(true),
                stands: String::new(),
            });
            s.put_chat(
                &agent,
                Chat::new(vec![waiting], false, String::new(), Level::Activity),
            );
        });
        settle(&mut rt, 8);
        let card = rt
            .elements()
            .into_iter()
            .find(|el| el.key.as_deref() == Some("ask-waiting"))
            .expect("the waiting ask is drawn");
        assert_eq!(
            (card.fill, card.border_color),
            (ink.ask_wash, Some(ink.ask_rule)),
            "{accent:?}: the waiting ask card did not keep its amber wash and edge"
        );

        let rt = scene("pane-cache", accent);
        assert!(
            rt.elements()
                .iter()
                .any(|el| el.path.contains("-bar-") && el.fill == ink.bar_ok),
            "{accent:?}: a cache hit did not keep its green"
        );

        let rt = scene("room-adjourn", accent);
        assert_eq!(
            fill(&rt, crate::dialog::CONFIRM),
            ink.danger,
            "{accent:?}: danger button did not keep its red"
        );
    }
}

#[test]
fn appearance_picks_by_pointer_and_pane_keys_in_the_next_frame() {
    use alfonso_core::wire::Link;
    use rune::{Key, KeyEvent, Mods};

    let mut rt = scene("settings-appearance", Accent::Ink);
    rt.update(|s, _| {
        s.settings_reads.calls = Some(Vec::new());
        *s.data.link = Link::Connected {
            modules: 5,
            ready: 5,
        };
    });
    settle(&mut rt, 4);
    let before = rt.state.settings_reads.calls.as_ref().unwrap().len();
    crate::gate::take_attempted();

    let bounds = |rt: &Runtime<App>, label: &str| {
        rt.elements()
            .into_iter()
            .find(|el| el.role == "radio" && el.label.as_deref() == Some(label))
            .unwrap_or_else(|| panic!("no accent radio {label}"))
            .rect
    };
    let blue_chip = bounds(&rt, "Blue");
    super::click(&mut rt, blue_chip);
    assert_eq!(rt.state.palette.accent, Accent::Blue);
    let blue = Srgb::rgb(0x2563eb).color();
    assert_eq!(rt.state.kit.c.border_focus, blue);
    let ink_chip = bounds(&rt, "Ink");
    super::click(&mut rt, ink_chip);
    assert_eq!(rt.state.palette.accent, Accent::Ink);

    let nav = rt
        .elements()
        .into_iter()
        .find(|el| el.role == "tab" && el.label.as_deref() == Some("Appearance & input"))
        .expect("Appearance navigation");
    super::click(&mut rt, nav.rect);
    let pane = rt
        .state
        .shown_panes(crate::state::FIRST)
        .iter()
        .find(|(_, component)| *component == crate::views::Component::Settings)
        .unwrap()
        .0;
    settle(&mut rt, 3);
    assert_eq!(super::keyboard_at(&rt), Some(crate::holder::pane_key(pane)));
    assert_eq!(*rt.state.windows.first().focused_pane, Some(pane));
    assert_ne!(
        fill(&rt, "settings-accent").hex(),
        rt.state.palette.sheet_3.hex(),
        "a click on the tab washed the row the pane reaches"
    );
    assert!(
        rt.elements()
            .iter()
            .any(|el| el.text.as_deref() == Some("Change accent")),
        "the status bar names the accent keys"
    );
    rt.key(KeyEvent {
        key: Key::Right,
        mods: Mods::default(),
    });
    rt.frame(0.);
    assert_eq!(rt.state.palette.accent, Accent::Blue);
    assert!(
        outline_painted(&rt, rect_of(&rt, "settings-accent").unwrap(), blue),
        "the next frame has the blue keyboard ring"
    );
    assert_eq!(
        rt.state.settings_reads.calls.as_ref().unwrap().len(),
        before,
        "picking an accent must send no Settings request"
    );
    assert!(
        crate::gate::take_attempted().is_empty(),
        "picking an accent must not ask for approval"
    );
}

#[test]
fn appearance_tab_visits_both_groups_and_the_input_dropdowns_before_moving_to_the_next_pane() {
    use alfonso_core::appearance::Theme as ThemeChoice;
    use rune::{
        Key,
        accesskit::{Role, Toggled},
    };

    use crate::views::{Axis, Child, Component, Extent, Node};

    let mut rt = scene("settings-appearance", Accent::Ink);
    let selected = crate::holder::pane_key(80);
    rt.update(|s, tx| {
        s.set_shown_root(Node::Split {
            axis: Axis::Row,
            children: [(80, Component::Settings), (81, Component::RoomList)]
                .map(|(id, component)| Child {
                    node: Node::pane(id, component),
                    size: Extent::Fr(1.),
                })
                .into(),
        });
        tx.focus(selected.clone(), true);
    });
    settle(&mut rt, 3);
    assert_eq!(super::keyboard_at(&rt), Some(selected));

    let focused = |rt: &Runtime<App>, label| {
        assert!(
            rt.elements()
                .iter()
                .any(|el| el.focused && el.label.as_deref() == Some(label))
        );
    };
    let status_says = |rt: &Runtime<App>, words| {
        rt.elements()
            .iter()
            .any(|el| el.text.as_deref() == Some(words))
    };
    super::press_key(&mut rt, Key::Tab);
    focused(&rt, "Light");
    assert!(status_says(&rt, "Change theme"));
    assert!(!status_says(&rt, "Change accent"));
    super::press_key(&mut rt, Key::Right);
    assert_eq!(rt.state.appearance.theme, ThemeChoice::Warm);
    assert_eq!(
        rt.state.palette.accent,
        Accent::Ink,
        "a Theme arrow must not also change Accent"
    );
    focused(&rt, "Warm");

    let tree = rt.accessibility_tree();
    let (_, theme) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.role() == Role::RadioGroup && node.label() == Some("Theme"))
        .expect("Theme radio group");
    assert_eq!(
        theme.size_of_set(),
        Some(alfonso_core::panes::settings::THEMES.len())
    );
    let (_, warm) = tree
        .nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .expect("focused Warm radio");
    assert!(theme.children().contains(&tree.focus));
    assert_eq!(warm.role(), Role::RadioButton);
    assert_eq!(warm.label(), Some("Warm"));
    assert_eq!(warm.position_in_set(), Some(1)); // AccessKit uses a zero-based position.
    assert_eq!(warm.toggled(), Some(Toggled::True));

    super::press_key(&mut rt, Key::Left);
    focused(&rt, "Light");
    assert_eq!(rt.state.appearance.theme, ThemeChoice::Light);
    super::press_key(&mut rt, Key::Tab);
    focused(&rt, "Ink");
    assert!(status_says(&rt, "Change accent"));
    assert!(!status_says(&rt, "Change theme"));
    super::press_key(&mut rt, Key::Right);
    focused(&rt, "Blue");
    assert_eq!(rt.state.palette.accent, Accent::Blue);
    assert_eq!(rt.state.appearance.theme, ThemeChoice::Light);
    super::press_with(&mut rt, Key::Tab, super::REVERSE_TAB);
    focused(&rt, "Light");
    super::press_key(&mut rt, Key::Tab);
    focused(&rt, "Blue");
    if alfonso_core::panes::settings::app_icon::offered() {
        super::press_key(&mut rt, Key::Tab);
        assert_eq!(
            super::keyboard_at(&rt).as_deref(),
            Some("app-icon-80-automatic")
        );
    }
    // The Input section's dropdowns come next, then the next pane.
    for at in 0..4 {
        super::press_key(&mut rt, Key::Tab);
        assert_eq!(
            super::keyboard_at(&rt),
            Some(format!("settings-input-80-{at}"))
        );
    }
    super::press_key(&mut rt, Key::Tab);
    assert_eq!(super::keyboard_at(&rt), Some(crate::holder::pane_key(81)));
}

#[test]
fn narrow_appearance_puts_the_chips_below_the_words_without_clipping() {
    let mut rt = window_of((760., 700.));
    show(&mut rt, "settings-appearance", Accent::Violet);
    let elements = rt.elements();
    let words = elements
        .iter()
        .find(|el| el.text.as_deref() == Some(alfonso_core::panes::settings::ACCENT_DESCRIPTION))
        .expect("description");
    let radios = elements
        .iter()
        .filter(|el| el.role == "radio" && el.path.contains("/accent-choices/"))
        .collect::<Vec<_>>();
    assert_eq!(radios.len(), 3);
    for radio in radios {
        assert!(
            radio.rect[1] >= words.rect[1] + words.rect[3],
            "{:?} must stand below the words",
            radio.label
        );
        assert!(
            radio.visible[2] >= radio.rect[2] - 1. && radio.visible[3] >= radio.rect[3] - 1.,
            "{:?} clipped: {:?} in {:?}",
            radio.label,
            radio.rect,
            radio.visible
        );
    }
}
