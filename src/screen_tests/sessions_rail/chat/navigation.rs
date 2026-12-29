//! The mode in which keys move between a quick session's panes, resize them
//! and zoom one. `w` on a pane itself starts it; it is the window's own, says
//! so in the status bar and by an outline round the pane the keyboard is on,
//! and changes nothing of the page under the session.

use alfonso_core::views::{Axis, Component, Extent, Node, RESIZE_STEP, column, row};
use rune::Color;

use super::super::isolation::listed_with_fonsos;
use super::super::{focus, focused, rect_of};
use super::panes::elsewhere;
use super::readers::{arrange, beside, every_reader, pane_of, serve, tabbed};
use super::*;
use crate::chat::quick::{IDENTITY, MORE};
use crate::holder::pane_key;
use crate::screen_tests::menus;
use crate::views::NodeView as _;

/// All of the page under the session that a key could change.
fn page(s: &App) -> impl PartialEq + std::fmt::Debug + use<> {
    let window = s.windows.first();
    let zoom = s.zoom_of(FIRST);
    (
        s.page_of(FIRST).root.clone(),
        s.view_of(FIRST).root.clone(),
        (zoom.pane, zoom.group),
        window.layout.on,
        [false, true].map(|redo| {
            let history = window.pages.layouts.get(&window.pages.shown);
            history.is_some_and(|history| history.can_take(redo))
        }),
    )
}

/// The session's panes, as they are laid out and zoomed.
fn panes(rig: &Rig) -> (Node, Option<u64>) {
    let visit = visit(&rig.rt);
    (visit.tree().clone(), visit.zoomed())
}

/// The pane the keys move on from, while they move between panes.
fn mode(rig: &Rig) -> Option<u64> {
    rig.rt.state.navigated_pane(FIRST)
}

fn press_with(rig: &mut Rig, key: Key, shift: bool) {
    let mods = Mods {
        shift,
        ..Mods::default()
    };
    rig.rt.key(KeyEvent { key, mods });
    rig.frames(3);
}

fn press(rig: &mut Rig, key: Key) {
    press_with(rig, key, false);
}

fn letter(rig: &mut Rig, letter: &str) {
    press(rig, Key::Text(letter.into()));
}

/// The window's shortcut `key`: with Command on a Mac, else Control.
fn chord(rig: &mut Rig, key: char, shift: bool) {
    let mods = Mods {
        cmd: true,
        ctrl: !cfg!(target_os = "macos"),
        logo: cfg!(target_os = "macos"),
        shift,
        ..Mods::default()
    };
    rig.rt.key(KeyEvent {
        key: Key::Command(key),
        mods,
    });
    rig.frames(4);
}

/// Gives pane `pane` the keyboard and starts the mode there.
#[track_caller]
fn start_on(rig: &mut Rig, pane: u64) {
    rig.rt.update(|_, tx| tx.focus(pane_key(pane), true));
    rig.frames(2);
    letter(rig, "w");
    assert_eq!(mode(rig), Some(pane), "w didn't start on the pane");
}

/// The panes drawn with layout mode's outline.
fn outlined(rig: &Rig) -> Vec<u64> {
    let ink = Some(rig.rt.state.palette.ink_3);
    let border = |pane: &u64| element(&rig.rt, &pane_key(*pane)).unwrap().border_color;
    let shown = visit(&rig.rt).tree().panes();
    shown
        .into_iter()
        .map(|(pane, _)| pane)
        .filter(|pane| border(pane) == ink)
        .collect()
}

/// What a screen reader is on: its name, and whether it is sent on from
/// there to something inside.
fn spoken(rig: &Rig) -> (String, bool) {
    let tree = rig.rt.accessibility_tree();
    let (_, node) = tree
        .nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .expect("something has the keyboard");
    let name = node.label().unwrap_or_default().to_owned();
    (name, node.active_descendant().is_some())
}

/// The words at the left of the status bar that are whole in sight, in
/// order: its caption, and each key with what it does.
fn bar(rt: &Runtime<App>) -> Vec<String> {
    let keys = element(rt, "status-keys").expect("the bar's keys").path;
    rt.elements()
        .into_iter()
        .filter(|e| !e.exiting && e.path.starts_with(&keys))
        .filter(|e| e.visible[2] >= e.rect[2] - 0.5 && e.visible[3] >= e.rect[3] - 0.5)
        .filter_map(|e| e.text)
        .collect()
}

const IN_MODE: [&str; 9] = [
    "PANES",
    "Arrows",
    "Move",
    "Shift+arrows",
    "Resize",
    "z",
    "Zoom",
    "Esc",
    "Done",
];

/// Studio's session over a page whose group is `body`, in a window of
/// `size`, its panes read and drawn.
fn over(size: (f32, f32), body: Node) -> Chat {
    let mut rig = connected(size);
    let a = rig.pair("fa", A);
    let row = row_of(Runner::ModelRunner.receipt(), A, "Studio", "qs_a");
    a.script.set_rows(vec![row]);
    rig.until("Studio's row listed", |rig| rig.rows(1, A) == ["qs_a"]);
    rig.ready_paired(A, &a);
    arrange(&mut rig, body);
    serve(&a);
    let chat = open(&mut rig, &a, "qs_a");
    rig.frames(3);
    Chat { rig, a, chat }
}

/// Two pairs of panes along `axis`: the Chat and the Context, then the
/// Breakdown and the Step log.
fn two_pairs(axis: Axis) -> Node {
    let pair = |nodes: [Node; 2]| {
        let children = nodes.map(|node| (node, Extent::Fr(1.))).to_vec();
        match axis {
            Axis::Row => row(children),
            Axis::Column => column(children),
        }
    };
    pair([
        pair([
            Node::pane(40, Component::Chat),
            Node::pane(41, Component::Context),
        ]),
        pair([
            Node::pane(42, Component::Breakdown),
            Node::pane(43, Component::StepLog),
        ]),
    ])
}

/// The sizes kept of the children of the split at `path`.
fn extents(rig: &Rig, path: &str) -> Vec<Extent> {
    let visit = visit(&rig.rt);
    let (_, children) = visit.tree().split_at(path).expect("a split");
    children.iter().map(|child| child.size).collect()
}

/// Where the divider after the first child of the split at `path` is drawn,
/// from the split's start.
fn divider(rig: &Rig, path: &str) -> f32 {
    rig.rt.state.layout_places(FIRST).splits[path][0]
}

/// `w` starts the mode from a pane itself and from nowhere else, whatever
/// mode the page under the session is in, and the mode says so.
#[test]
fn w_on_a_pane_itself_starts_moving_between_the_sessions_panes() {
    for layout in [false, true] {
        let (mut rig, a) = listed_with_fonsos();
        arrange(&mut rig, every_reader());
        serve(&a);
        rig.rt
            .update(|s, _| s.windows.first_mut().layout.on = layout);
        let chat = open(&mut rig, &a, "qs_a");
        until_drawn(&mut rig, "/ 99k");
        let before = page(&rig.rt.state);
        let there = panes(&rig);
        let pane = pane(&rig.rt);

        // With nothing focused, in the message box and on a tab, `w` is not
        // the pane's.
        rig.rt.update(|_, tx| tx.blur());
        letter(&mut rig, "w");
        assert_eq!(mode(&rig), None);
        type_words(&mut rig.rt, &chat, "ho");
        letter(&mut rig, "w");
        assert_eq!(box_words(&rig, &chat).as_deref(), Some("how"));
        assert!(!bar(&rig.rt).contains(&"Panes".to_owned()));
        assert_eq!(mode(&rig), None);
        focus(&mut rig.rt, &format!("tab-{pane}-chat"));
        letter(&mut rig, "w");
        assert_eq!(mode(&rig), None);

        // On the pane itself the bar names it after the pane's own keys.
        focus(&mut rig.rt, &pane_key(pane));
        let words = bar(&rig.rt);
        let at = words.iter().position(|word| word == "Panes");
        let at = at.unwrap_or_else(|| panic!("{words:?}"));
        assert_eq!(words[at - 1], "w");
        assert!(at > 2 && words[0] == "CHAT", "{words:?}");
        assert_eq!(words[at + 2], "Commands", "{words:?}");
        assert!(outlined(&rig).is_empty(), "layout mode {layout}");

        letter(&mut rig, "w");
        assert_eq!(mode(&rig), Some(pane));
        assert_eq!(bar(&rig.rt), IN_MODE);
        assert_eq!(outlined(&rig), [pane], "layout mode {layout}");
        assert_eq!(focused(&rig.rt), Some(pane_key(pane)));
        // Another window showing the session is in no such mode.
        rig.rt.update(|s, _| {
            s.open_test_window("w2");
            let w2 = s.windows.id(Some("w2")).unwrap();
            assert!(area::open_chat(s, w2, &row_key(A, "qs_a")));
            assert_eq!(s.navigated_pane(w2), None);
        });

        // Of the keys layout mode has, none splits, joins, closes or undoes
        // anything here, and none reaches the Chat.
        for key in [
            "v", "s", "x", "t", "u", "a", "r", "g", "n", "q", "d", "m", "4", " ", "]",
        ] {
            letter(&mut rig, key);
            assert_eq!(mode(&rig), Some(pane), "{key}");
        }
        for key in ["X", "Z", "G"] {
            press_with(&mut rig, Key::Text(key.into()), true);
        }
        for key in [Key::Home, Key::End, Key::PageUp, Key::Backspace] {
            press(&mut rig, key);
        }
        for shift in [false, true] {
            chord(&mut rig, 'z', shift);
        }
        assert_eq!(mode(&rig), Some(pane));
        assert_eq!(panes(&rig), there);
        assert_eq!(page(&rig.rt.state), before);
        assert!(rig.rt.state.windows.first().dialog.is_none());
        assert_eq!(box_words(&rig, &chat).as_deref(), Some("how"));
        assert_eq!(rig.rt.state.windows.first().layout.on, layout);
    }
}

/// Arrows go to the pane on that side, and Tab to the next one round; the
/// pane reached has the keyboard, the outline and the screen reader, a
/// strip of one row too.
#[test]
fn arrows_and_tab_move_the_keyboard_and_its_outline_between_the_panes() {
    let Chat { mut rig, .. } = beside(every_reader(), |_| {});
    until_drawn(&mut rig, "/ 99k");
    let [chat, context, breakdown, steps] = [
        Component::Chat,
        Component::Context,
        Component::Breakdown,
        Component::StepLog,
    ]
    .map(|component| pane_of(&rig.rt, component));
    assert!(
        element(&rig.rt, &format!("context-live-strip-{context}")).is_some(),
        "the Context is a strip"
    );
    let on = |rig: &Rig, pane: u64, shows: Component, after: &str| {
        assert_eq!(mode(rig), Some(pane), "{after}");
        assert_eq!(focused(&rig.rt), Some(pane_key(pane)), "{after}");
        assert_eq!(outlined(rig), [pane], "{after}");
        assert_eq!(spoken(rig), (shows.title().to_owned(), false), "{after}");
    };
    // The Chat's arrows mark a row, which is where a screen reader is sent
    // from the pane. In the mode it is on the pane.
    focus(&mut rig.rt, &pane_key(chat));
    press(&mut rig, Key::Up);
    assert_eq!(spoken(&rig), (Component::Chat.title().to_owned(), true));
    letter(&mut rig, "w");
    on(&rig, chat, Component::Chat, "w");

    let there = panes(&rig);
    press(&mut rig, Key::Left);
    on(&rig, chat, Component::Chat, "left from the edge");
    press(&mut rig, Key::Right);
    let reached = mode(&rig).unwrap();
    assert!([context, breakdown, steps].contains(&reached));
    while mode(&rig) != Some(context) {
        press(&mut rig, Key::Up);
    }
    on(&rig, context, Component::Context, "up to the strip");
    press(&mut rig, Key::Up);
    on(&rig, context, Component::Context, "up from the edge");
    press(&mut rig, Key::Down);
    on(&rig, breakdown, Component::Breakdown, "down once");
    press(&mut rig, Key::Down);
    on(&rig, steps, Component::StepLog, "down twice");
    press(&mut rig, Key::Left);
    on(&rig, chat, Component::Chat, "left again");

    for (pane, shows) in [
        (context, Component::Context),
        (breakdown, Component::Breakdown),
        (steps, Component::StepLog),
        (chat, Component::Chat),
    ] {
        press(&mut rig, Key::Tab);
        on(&rig, pane, shows, "Tab");
    }
    for pane in [steps, breakdown, context, chat, steps] {
        press_with(&mut rig, Key::Tab, true);
        assert_eq!(mode(&rig), Some(pane));
    }
    assert_eq!(panes(&rig), there, "moving changed the panes");

    // A press on another pane goes on from there. After a press a border
    // takes its colour over some frames.
    let [x, y, ..] = rect_of(&rig.rt, &pane_key(breakdown)).unwrap();
    crate::screen_tests::click(&mut rig.rt, [x + 6., y + 12., 0., 0.]);
    rig.frames(60);
    on(&rig, breakdown, Component::Breakdown, "a press");
}

/// How everything in pane `pane` that has a key looks and is told.
fn looks(rig: &Rig, pane: u64) -> Vec<(String, Color, Option<Color>, bool)> {
    let under = format!("/{}/", pane_key(pane));
    rig.rt
        .elements()
        .into_iter()
        .filter(|e| !e.exiting && e.path.contains(&under))
        .filter_map(|e| Some((e.key?, e.fill, e.border_color, e.item_selected)))
        .collect()
}

/// The map's and the Step log's own arrows and Return wait: the mark each
/// left on a box or a step stays there, and Return only ends the mode.
#[test]
fn a_reader_keeps_its_place_and_opens_nothing_while_keys_move_between_panes() {
    let body = row(vec![
        (Node::pane(40, Component::Chat), Extent::Fr(1.)),
        (Node::pane(43, Component::StepLog), Extent::Fr(1.)),
        (Node::pane(44, Component::ContextMap), Extent::Fr(1.)),
    ]);
    let Chat { mut rig, .. } = beside(body, |_| {});
    let map = pane_of(&rig.rt, Component::ContextMap);
    let steps = pane_of(&rig.rt, Component::StepLog);
    rig.until("the map drawn", |rig| {
        element(&rig.rt, &format!("context-map-{map}")).is_some()
    });
    rig.frames(3);
    for (pane, there, back) in [(map, Key::Left, Key::Right), (steps, Key::Right, Key::Left)] {
        focus(&mut rig.rt, &pane_key(pane));
        press(&mut rig, Key::Home);
        press(&mut rig, Key::Down);
        let marked = looks(&rig, pane);
        press(&mut rig, Key::Up);
        assert_ne!(looks(&rig, pane), marked, "its own arrows move its mark");
        press(&mut rig, Key::Down);
        assert_eq!(looks(&rig, pane), marked);

        letter(&mut rig, "w");
        for key in [Key::Down, Key::Up, there] {
            press(&mut rig, key);
        }
        assert_ne!(mode(&rig), Some(pane), "the arrow didn't leave the pane");
        press(&mut rig, back);
        assert_eq!(mode(&rig), Some(pane));
        let before = panes(&rig);
        press(&mut rig, Key::Enter);
        assert_eq!(mode(&rig), None);
        assert_eq!(focused(&rig.rt), Some(pane_key(pane)));
        assert_eq!(panes(&rig), before);
        assert!(rig.rt.state.windows.first().dialog.is_none());
        assert_eq!(looks(&rig, pane), marked, "the mark moved");
        // The arrows are the pane's again.
        press(&mut rig, Key::Up);
        assert_ne!(looks(&rig, pane), marked);
    }
}

/// Shift and an arrow move the divider on that side of the pane, the one
/// further out where the pane ends its own split, and no other.
#[test]
fn shift_and_an_arrow_move_the_divider_on_that_side_alone() {
    for (axis, size, back, on, across) in [
        (
            Axis::Row,
            (2600., 900.),
            Key::Left,
            Key::Right,
            [Key::Up, Key::Down],
        ),
        (
            Axis::Column,
            (1100., 2600.),
            Key::Up,
            Key::Down,
            [Key::Left, Key::Right],
        ),
    ] {
        let Chat { mut rig, .. } = over(size, two_pairs(axis));
        let before = page(&rig.rt.state);
        let first = panes(&rig);
        let [chat, context, breakdown, steps] = [
            Component::Chat,
            Component::Context,
            Component::Breakdown,
            Component::StepLog,
        ]
        .map(|component| pane_of(&rig.rt, component));
        // Which pane, which arrow, which split's divider, and which way.
        let moves = [
            (context, &on, "v", 1.),
            (breakdown, &back, "v", -1.),
            (chat, &on, "v.0", 1.),
            (context, &back, "v.0", -1.),
            (breakdown, &on, "v.1", 1.),
            (steps, &back, "v.1", -1.),
        ];
        for (pane, key, path, way) in moves {
            start_on(&mut rig, pane);
            let was = divider(&rig, path);
            let others: Vec<_> = ["v", "v.0", "v.1"]
                .into_iter()
                .filter(|other| *other != path)
                .map(|other| (other, extents(&rig, other)))
                .collect();
            press_with(&mut rig, key.clone(), true);
            let by = divider(&rig, path) - was;
            assert!((by - way * RESIZE_STEP).abs() < 0.1, "{key:?} {path}: {by}");
            for (other, sizes) in others {
                assert_eq!(extents(&rig, other), sizes, "{key:?} moved {other} too");
            }
            assert_eq!(mode(&rig), Some(pane), "still moving, from the same pane");
            assert_eq!(focused(&rig.rt), Some(pane_key(pane)));
            letter(&mut rig, "w");
        }

        // Nothing moves past the view's edge or across the split.
        let there = panes(&rig);
        start_on(&mut rig, chat);
        press_with(&mut rig, back.clone(), true);
        for key in &across {
            press_with(&mut rig, key.clone(), true);
        }
        letter(&mut rig, "w");
        start_on(&mut rig, steps);
        press_with(&mut rig, on.clone(), true);
        letter(&mut rig, "w");
        assert_eq!(panes(&rig), there);

        // At its stop the divider stays, though the one further along has
        // room on both sides, and comes back at once.
        start_on(&mut rig, context);
        let inner = [extents(&rig, "v.0"), extents(&rig, "v.1")];
        let mut last = divider(&rig, "v");
        for _ in 0..60 {
            press_with(&mut rig, on.clone(), true);
            let now = divider(&rig, "v");
            assert!(now >= last && now - last < RESIZE_STEP + 0.1);
            last = now;
        }
        let stopped = panes(&rig);
        press_with(&mut rig, on.clone(), true);
        assert_eq!(panes(&rig), stopped, "moved past its stop");
        assert_eq!([extents(&rig, "v.0"), extents(&rig, "v.1")], inner);
        let least = rig.rt.state.least_lengths(FIRST, "v");
        let places = rig.rt.state.layout_places(FIRST);
        assert!((places.splits["v"][1] - least[1]).abs() < 0.6);
        press(&mut rig, on.clone());
        assert_eq!(mode(&rig), Some(breakdown));
        press_with(&mut rig, back.clone(), true);
        assert!((divider(&rig, "v") - last + RESIZE_STEP).abs() < 0.1);
        assert_ne!(panes(&rig), first);
        assert_eq!(page(&rig.rt.state), before);
    }
}

/// A divider already at its stop that a key pushes further stays the page's
/// own, so another window's resize of it still shows.
#[test]
fn a_push_that_moves_nothing_keeps_the_pages_sizes() {
    let body = row(vec![
        (Node::pane(40, Component::Chat), Extent::Fr(1.)),
        (Node::pane(42, Component::Breakdown), Extent::Px(10.)),
    ]);
    let Chat { mut rig, .. } = beside(body, |_| {});
    let before = extents(&rig, "v");
    let chat = pane(&rig.rt);
    start_on(&mut rig, chat);
    press_with(&mut rig, Key::Right, true);
    assert_eq!(extents(&rig, "v"), before);
    press_with(&mut rig, Key::Right, false);
    press_with(&mut rig, Key::Left, true);
    assert_ne!(extents(&rig, "v"), before);
}

/// `z` shows the pane alone and all of them again, also one drawn as a bare
/// strip. While it is alone nothing out of sight is moved to or resized.
#[test]
fn z_zooms_the_pane_and_nothing_out_of_sight_moves_meanwhile() {
    let Chat { mut rig, .. } = beside(every_reader(), |_| {});
    let before = page(&rig.rt.state);
    let whole = panes(&rig);
    let context = pane_of(&rig.rt, Component::Context);
    start_on(&mut rig, context);
    letter(&mut rig, "z");
    assert_eq!(visit(&rig.rt).zoomed(), Some(context));
    assert_eq!(mode(&rig), Some(context));
    assert_eq!(outlined(&rig), [context]);
    assert_eq!(spoken(&rig), (Component::Context.title().to_owned(), false));
    let mut words = IN_MODE;
    words[6] = crate::holder::RESTORE;
    assert_eq!(bar(&rig.rt), words);
    // A held key zooms once.
    for _ in 0..3 {
        rig.rt.repeat_key(KeyEvent {
            key: Key::Text("z".into()),
            mods: Mods::default(),
        });
    }
    rig.frames(2);
    assert_eq!(visit(&rig.rt).zoomed(), Some(context));

    for key in [Key::Left, Key::Right, Key::Up, Key::Down, Key::Tab] {
        for shift in [false, true] {
            press_with(&mut rig, key.clone(), shift);
            assert_eq!(mode(&rig), Some(context), "{key:?}, Shift {shift}");
        }
    }
    letter(&mut rig, "z");
    assert_eq!(panes(&rig), whole);
    assert_eq!(mode(&rig), Some(context));
    assert_eq!(focused(&rig.rt), Some(pane_key(context)));
    assert_eq!(page(&rig.rt.state), before);
}

/// Escape, Return and `w` end the mode and leave its zoom and its sizes, and
/// only `w` starts it again.
#[test]
fn the_ways_out_keep_what_was_done() {
    let Chat { mut rig, .. } = beside(every_reader(), |_| {});
    let chat = pane(&rig.rt);
    for out in [Key::Escape, Key::Enter, Key::Text("w".into())] {
        let first = panes(&rig);
        start_on(&mut rig, chat);
        press_with(&mut rig, Key::Left, true);
        press_with(&mut rig, Key::Right, true);
        press_with(&mut rig, Key::Right, true);
        letter(&mut rig, "z");
        let done = panes(&rig);
        assert_ne!(done, first);
        press(&mut rig, out.clone());
        assert_eq!(mode(&rig), None, "{out:?}");
        assert_eq!(panes(&rig), done, "{out:?}");
        assert!(outlined(&rig).is_empty());
        assert_eq!(focused(&rig.rt), Some(pane_key(chat)), "{out:?}");
        assert!(bar(&rig.rt).contains(&"Panes".to_owned()));
        assert!(shown(&rig).is_some(), "{out:?} left the session");
        // Zoomed out again, from the mode.
        letter(&mut rig, "w");
        letter(&mut rig, "z");
        assert_eq!(visit(&rig.rt).zoomed(), None);
        letter(&mut rig, "w");
    }
    // A held `w` starts the mode, and doesn't end it as it repeats.
    letter(&mut rig, "w");
    for _ in 0..4 {
        rig.rt.repeat_key(KeyEvent {
            key: Key::Text("w".into()),
            mods: Mods::default(),
        });
    }
    rig.frames(2);
    assert_eq!(mode(&rig), Some(chat));
}

/// The mode is over once the keyboard goes anywhere but to another of the
/// panes, and doesn't come back with it.
#[test]
fn the_mode_ends_when_the_keyboard_leaves_the_panes() {
    let Chat { mut rig, chat, .. } = beside(every_reader(), |_| {});
    let pane = pane(&rig.rt);
    let back_on = |rig: &mut Rig, after: &str| {
        assert_eq!(mode(rig), None, "{after}");
        assert!(outlined(rig).is_empty(), "{after}");
        press(rig, Key::Escape);
        focus(&mut rig.rt, &pane_key(pane));
        assert_eq!(focused(&rig.rt), Some(pane_key(pane)), "{after}");
        assert_eq!(mode(rig), None, "{after}: it came back");
        assert!(rig.rt.state.windows.first().dialog.is_none());
        assert!(shown(rig).is_some());
    };

    // Into the message box, onto a tab, and nowhere.
    start_on(&mut rig, pane);
    let words = field(&rig.rt, &chat);
    focus(&mut rig.rt, &words);
    letter(&mut rig, "w");
    assert_eq!(box_words(&rig, &chat).as_deref(), Some("w"));
    back_on(&mut rig, "the message box");
    start_on(&mut rig, pane);
    click_key(&mut rig.rt, &format!("tab-{pane}-context map"));
    back_on(&mut rig, "a tab");
    click_key(&mut rig.rt, &format!("tab-{pane}-chat"));
    start_on(&mut rig, pane);
    rig.rt.update(|_, tx| tx.blur());
    rig.frames(2);
    back_on(&mut rig, "no focus");

    // Whatever opens over the window.
    start_on(&mut rig, pane);
    chord(&mut rig, 'k', false);
    assert!(rig.rt.state.windows.first().dialog.is_some());
    back_on(&mut rig, "the commands");
    start_on(&mut rig, pane);
    let [x, y, ..] = rect_of(&rig.rt, &pane_key(pane)).unwrap();
    menus::secondary(&mut rig.rt, [x + 8., y + 12., 0., 0.]);
    assert_eq!(menus::labels(&rig.rt), ["Zoom"]);
    back_on(&mut rig, "the pane's menu");
    start_on(&mut rig, pane);
    click_key(&mut rig.rt, "chat-detail-open");
    assert!(rig.rt.state.windows.first().chat_detail_open.is_some());
    back_on(&mut rig, "the Chat's settings");
    start_on(&mut rig, pane);
    click_key(&mut rig.rt, MORE);
    back_on(&mut rig, "the session's actions");
}

/// The window stops being the active one and is active again, with no frame
/// between: the keyboard is still on the pane, and the mode is over.
#[test]
fn the_mode_ends_when_the_window_stops_being_the_active_one() {
    let Chat { mut rig, .. } = beside(every_reader(), |_| {});
    rig.rt.window_focus(true);
    rig.frames(2);
    let pane = pane(&rig.rt);
    start_on(&mut rig, pane);
    rig.rt.window_focus(false);
    rig.rt.window_focus(true);
    rig.frames(2);
    assert_eq!(mode(&rig), None);
    assert_eq!(focused(&rig.rt), Some(pane_key(pane)));
    assert!(outlined(&rig).is_empty());
}

/// The mode belongs to the panes it was started on: Back to the session and
/// panes another window's change put in their place are without it, and a
/// key meant for the mode then does nothing to either.
#[test]
fn the_mode_ends_with_the_panes_it_was_started_on() {
    let (mut rig, a) = listed_with_fonsos();
    also_listed(&mut rig, &a, 1, second_row());
    arrange(&mut rig, two_pairs(Axis::Row));
    serve(&a);
    open(&mut rig, &a, "qs_a");
    let pane = pane(&rig.rt);
    start_on(&mut rig, pane);
    open(&mut rig, &a, "qs_b");
    assert_eq!(mode(&rig), None);
    queue_chat(&a, Runner::ModelRunner, Archive::ChatV2);
    back(&mut rig.rt);
    rig.frames(3);
    assert_eq!(super::pane(&rig.rt), pane);
    focus(&mut rig.rt, &pane_key(pane));
    assert_eq!(mode(&rig), None, "Back brought it back");

    start_on(&mut rig, pane);
    elsewhere(&mut rig, |root| {
        let Node::Group { root, .. } = root else {
            panic!("the page is one group");
        };
        let Node::Split { children, .. } = &mut **root else {
            panic!("two pairs");
        };
        children[0].size = Extent::Fr(3.);
    });
    let there = panes(&rig);
    let before = page(&rig.rt.state);
    press_with(&mut rig, Key::Right, true);
    letter(&mut rig, "z");
    assert_eq!(mode(&rig), None, "the panes are other ones");
    assert_eq!(panes(&rig), there);
    assert_eq!(page(&rig.rt.state), before);

    // Back out of the session: the page's own keys are as they were.
    letter(&mut rig, "w");
    assert_eq!(mode(&rig), Some(pane));
    super::super::entry::history_back(&mut rig.rt);
    rig.frames(3);
    assert_eq!(shown(&rig), None);
    assert_eq!(mode(&rig), None);
    assert!(!rig.rt.state.windows.first().layout.on);
}

/// While a second session could be the one shown, so the list can't say that
/// its row still names it, the pane that names the session goes on naming it
/// as the last known, drawn and spoken, and keys go on moving between the
/// panes.
#[test]
fn the_sessions_name_stays_while_its_row_is_in_doubt_and_after() {
    let Chat {
        mut rig, a, chat, ..
    } = beside(every_reader(), |_| {});
    let named = identity(&rig.rt);
    let breakdown = pane_of(&rig.rt, Component::Breakdown);
    start_on(&mut rig, breakdown);
    letter(&mut rig, "z");
    assert_eq!(identity(&rig.rt), named);
    let words = |rig: &Rig| {
        let label = element(&rig.rt, IDENTITY).expect("the session's name");
        assert!(label.path.contains(&format!("/{}/", pane_key(breakdown))));
        let under: Vec<String> = rig
            .rt
            .elements()
            .into_iter()
            .filter(|e| !e.exiting && e.path.starts_with(&label.path))
            .filter_map(|e| e.text)
            .collect();
        under.concat()
    };
    let drawn = words(&rig);

    also_listed(&mut rig, &a, 1, super::proof::rival("qs_rival", None));
    let last_known = crate::chat::quick::LAST_KNOWN;
    assert_eq!(identity(&rig.rt), format!("{named}{last_known}"));
    assert!(words(&rig).ends_with(last_known), "{}", words(&rig));
    assert_eq!(mode(&rig), Some(breakdown));
    assert_eq!(outlined(&rig), [breakdown]);
    letter(&mut rig, "z");
    press(&mut rig, Key::Left);
    assert_eq!(mode(&rig), Some(pane(&rig.rt)));
    letter(&mut rig, "z");
    letter(&mut rig, "z");
    press(&mut rig, Key::Right);
    while mode(&rig) != Some(breakdown) {
        press(&mut rig, Key::Tab);
    }
    letter(&mut rig, "z");

    queue_chat(&a, Runner::ModelRunner, Archive::ChatV2);
    a.script.set_rows(vec![row_of(
        Runner::ModelRunner.receipt(),
        A,
        "Studio",
        "qs_a",
    )]);
    a.notice(&json!({"version": 2, "changed": ["qs_a"], "deleted": ["qs_rival"]}));
    rig.until("the row proved again", |rig| identity(&rig.rt) == named);
    assert_eq!(words(&rig), drawn);
    assert_eq!(shown(&rig), Some(chat));
    assert_eq!(mode(&rig), Some(breakdown));
}

/// In a tall window a pane of two tabs over the Chat is pushed as low as it
/// goes, by keys and by the divider: its header and the words of whichever
/// tab shows are in sight, and so are the Chat's and its message box.
#[test]
fn a_low_pane_with_tabs_and_the_chat_under_it_stay_readable() {
    let body = column(vec![
        (
            tabbed(41, &[Component::Context, Component::Breakdown]),
            Extent::Fr(1.),
        ),
        (Node::pane(40, Component::Chat), Extent::Fr(1.)),
    ]);
    let Chat { mut rig, chat, .. } = over((1280., 1800.), body);
    until_drawn(&mut rig, "/ 99k");
    let low = pane_of(&rig.rt, Component::Context);
    let talk = pane(&rig.rt);
    let whole = |rig: &Rig, words: &str| {
        let drawn = rig.rt.elements();
        let found = drawn
            .iter()
            .find(|e| !e.exiting && e.text.as_deref() == Some(words));
        let found = found.unwrap_or_else(|| panic!("{words:?} not drawn"));
        assert!(
            found.visible[3] >= found.rect[3] - 0.5 && found.visible[2] > 0.,
            "{words:?} is cut: {:?} of {:?}",
            found.visible,
            found.rect
        );
    };
    let [context, breakdown] =
        [Component::Context, Component::Breakdown].map(|tab| tab.tab_title());
    let show = |rig: &mut Rig, tab: &str| {
        click_key(&mut rig.rt, &format!("tab-{low}-{}", tab.to_lowercase()));
        rig.frames(3);
    };
    // What the Breakdown says as low as it goes is its caption, the total and
    // the bar in one row, and with more room its parts by name.
    let readable = |rig: &mut Rig, parts: &str| {
        let least = rig.rt.state.least_lengths(FIRST, "v");
        for (at, pane) in [low, talk].into_iter().enumerate() {
            let [_, _, _, high] = rect_of(&rig.rt, &format!("pane-inset-{pane}")).unwrap();
            assert!(high >= least[at] - 0.5, "{high} is under {}", least[at]);
        }
        whole(rig, context);
        whole(rig, breakdown);
        whole(rig, "/ 99k");
        whole(rig, Runner::ModelRunner.reply());
        let [_, top, _, high] = element(&rig.rt, &field(&rig.rt, &chat)).unwrap().visible;
        assert!(high > 10. && top + high <= 1800.);
        show(rig, breakdown);
        whole(rig, parts);
        show(rig, context);
        whole(rig, "/ 99k");
    };

    start_on(&mut rig, talk);
    for _ in 0..60 {
        press_with(&mut rig, Key::Up, true);
    }
    let least = rig.rt.state.least_lengths(FIRST, "v");
    assert!((divider(&rig, "v") - least[0]).abs() < 0.6);
    readable(&mut rig, "BREAKDOWN");

    // The pointer pulls it down and pushes it up again, past its stop.
    let [x, y, w, h] = rect_of(&rig.rt, "gap-v-0").unwrap();
    let (x, y) = (x + w / 2., y + h / 2.);
    for (from, to, parts) in [
        (y, y + 300., "Reasoning"),
        (y + 300., y - 200., "BREAKDOWN"),
    ] {
        rig.rt.pointer_move(x, from);
        rig.rt.pointer_down(x, from);
        rig.rt.pointer_move(x, to);
        rig.frames(2);
        rig.rt.pointer_up(x, to);
        rig.frames(3);
        readable(&mut rig, parts);
    }
}

/// A drag of a divider leaves the keyboard on its pane, and the mode on.
#[test]
fn a_divider_dragged_in_the_mode_leaves_it_on() {
    let Chat { mut rig, .. } = beside(every_reader(), |_| {});
    let pane = pane(&rig.rt);
    start_on(&mut rig, pane);
    let was = divider(&rig, "v");
    let [x, y, w, h] = rect_of(&rig.rt, "gap-v-0").unwrap();
    let (x, y) = (x + w / 2., y + h / 2.);
    rig.rt.pointer_move(x, y);
    rig.rt.pointer_down(x, y);
    rig.rt.pointer_move(x - 60., y);
    rig.frames(2);
    // A key meanwhile leaves the divider to the pointer.
    press_with(&mut rig, Key::Right, true);
    assert!((divider(&rig, "v") - was + 60.).abs() < 1.5);
    rig.rt.pointer_up(x - 60., y);
    rig.frames(3);
    assert!((divider(&rig, "v") - was + 60.).abs() < 1.5);
    assert_eq!(mode(&rig), Some(pane));
    assert_eq!(focused(&rig.rt), Some(pane_key(pane)));
}

/// The bar shows every key of the mode in a window 980 points wide. In a
/// narrower one the others give way to the way out, never the reverse.
#[test]
fn the_way_out_is_the_last_hint_a_narrow_bar_drops() {
    for width in [980., 760., 620., 540.] {
        let Chat { mut rig, .. } = over(
            (width, 640.),
            tabbed(40, &[Component::Chat, Component::ContextMap]),
        );
        let pane = pane(&rig.rt);
        start_on(&mut rig, pane);
        let words = bar(&rig.rt);
        assert_eq!(words[words.len() - 2..], ["Esc", "Done"], "{width}");
        if width == 980. {
            assert_eq!(words, IN_MODE);
        }
        if width == 540. {
            assert!(words.len() < IN_MODE.len(), "nothing gave way: {words:?}");
        }
        assert_eq!(words[..words.len() - 2], IN_MODE[..words.len() - 2]);
    }
}
