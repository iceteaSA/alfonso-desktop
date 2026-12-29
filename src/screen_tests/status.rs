use alfonso_core::input::RETURN;
use alfonso_core::window_keys::{StatusMode, status_keys};
use alfonso_core::wire::Link;
use rune::{ElementInfo, Key, Runtime};

use super::{focus_message_box, keyboard_at, press_key, press_text, settle, window_of};
use crate::holder::pane_key;
use crate::state::App;
use crate::ui::MOD;
use crate::views::Component;

fn wide_window() -> Runtime<App> {
    window_of((1728., 900.))
}

fn focus(rt: &mut Runtime<App>, matches: impl Fn(Component) -> bool) -> u64 {
    let (pane, _) = rt
        .state
        .view_of(crate::state::FIRST)
        .root
        .panes()
        .into_iter()
        .find(|(_, c)| matches(*c))
        .unwrap();
    rt.update(|_, tx| tx.focus(pane_key(pane), false));
    settle(rt, 2);
    assert_eq!(keyboard_at(rt), Some(pane_key(pane)));
    pane
}

fn keyed<'a>(elements: &'a [ElementInfo], key: &str) -> &'a ElementInfo {
    elements
        .iter()
        .find(|el| !el.exiting && el.key.as_deref() == Some(key))
        .unwrap()
}

fn inside(parent: &ElementInfo, child: &ElementInfo) -> bool {
    child
        .path
        .strip_prefix(&parent.path)
        .is_some_and(|tail| tail.starts_with('/'))
}

fn visible(el: &ElementInfo) -> bool {
    !el.exiting && el.visible[2] > 0. && el.visible[3] > 0.
}

fn words(rt: &Runtime<App>) -> Vec<String> {
    let elements = rt.elements();
    let keys = keyed(&elements, "status-keys");
    let mut text: Vec<_> = elements
        .iter()
        .filter(|el| inside(keys, el) && visible(el) && el.text.is_some())
        .collect();
    text.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
    text.into_iter()
        .map(|el| el.text.clone().unwrap())
        .collect()
}

fn window_words() -> Vec<String> {
    ["Tab", "Next pane", "g", "Jump to a pane"]
        .map(str::to_string)
        .into_iter()
        .chain([
            format!("{MOD}K"),
            "Commands".into(),
            format!("{MOD}1–9"),
            "Fonso".into(),
        ])
        .collect()
}

/// A key chord as the status bar writes it on this platform.
fn chord(mac: &str, other: &str) -> String {
    if cfg!(target_os = "macos") {
        mac
    } else {
        other
    }
    .to_string()
}

/// A wide window showing the recorded chat alone, which holds a reply for
/// Quote to take, with the chat holding the keyboard.
fn recorded_chat() -> (Runtime<App>, String) {
    let mut rt = wide_window();
    let agent = crate::rail::order(&rt.state.model, None)[0].id.clone();
    rt.update(|s, tx| {
        s.show_alone(agent.clone());
        super::chat_quotes::put_page(s, &agent);
        tx.focus(pane_key(2), false);
    });
    settle(&mut rt, 3);
    assert_eq!(keyboard_at(&rt), Some(pane_key(2)));
    (rt, agent)
}

#[test]
fn letters_after_click_are_not_commands_in_the_status_bar() {
    let (mut rt, agent) = recorded_chat();
    super::chat_shortcuts::give_a_model(&mut rt, &agent);
    let before = words(&rt);
    let commands = [["q", "Quote"], ["s", "Send now"], ["m", "Model"]];
    for command in commands {
        assert!(
            before.windows(2).any(|pair| pair == command),
            "{command:?}: {before:?}"
        );
    }
    let [x, y, _, _] = super::rect_of(&rt, &pane_key(2)).unwrap();
    super::click(&mut rt, [x + 12., y + 12., 0., 0.]);
    assert_eq!(keyboard_at(&rt), Some(pane_key(2)));
    let after = words(&rt);
    for command in commands.into_iter().chain([["g", "Jump to a pane"]]) {
        assert!(
            !after.windows(2).any(|pair| pair == command),
            "{command:?}: {after:?}"
        );
    }
    assert!(
        after.windows(2).any(|pair| pair == ["↑↓", "Move"]),
        "{after:?}"
    );
    assert!(
        after.windows(2).any(|pair| pair == ["Tab", "Next pane"]),
        "{after:?}"
    );
}

#[test]
fn status_bar_names_the_chat_letters_in_the_pane_and_its_typing_keys_in_the_message_box() {
    let (mut rt, _) = recorded_chat();
    let letters: Vec<_> = [
        "CHAT",
        RETURN,
        "Write",
        "↑↓",
        "Move",
        "1–4",
        "Detail",
        "d",
        "Chat settings",
        "q",
        "Quote",
        "s",
        "Send now",
    ]
    .map(str::to_string)
    .into_iter()
    .chain(window_words())
    .collect();
    assert_eq!(words(&rt), letters);
    // The letters type in the message box, and Tab and g do too, so the
    // bar names the chords that work there instead.
    focus_message_box(&mut rt);
    let typing: Vec<_> = [
        "CHAT".to_string(),
        // Nothing runs in the recorded chat, so only the key that sends
        // unmodified is named, as the Input settings write it.
        RETURN.into(),
        "Send".into(),
        chord("⌘'", "Ctrl+'"),
        "Quote".into(),
        chord("⌘D", "Ctrl+D"),
        "Chat settings".into(),
        "/".into(),
        "Commands".into(),
        "@".into(),
        "Name a Fonso".into(),
        "Esc".into(),
        "Leave the box".into(),
        format!("{MOD}K"),
        "Commands".into(),
        format!("{MOD}1–9"),
        "Fonso".into(),
    ]
    .into();
    assert_eq!(words(&rt), typing);
    press_key(&mut rt, Key::Escape);
    settle(&mut rt, 2);
    assert_eq!(keyboard_at(&rt), Some(pane_key(2)));
    assert_eq!(words(&rt), letters);
}

#[test]
fn typing_keys_name_send_now_while_a_message_waits_and_model_where_the_chat_offers_it() {
    let send_now = chord("⌘⇧Return", "Ctrl+Shift+Enter");
    let model = chord("⌘⇧M", "Ctrl+Shift+M");
    let named = |rt: &Runtime<App>, key: &str, what: &str| {
        words(rt).windows(2).any(|pair| pair == [key, what])
    };
    let (mut rt, _) = recorded_chat();
    focus_message_box(&mut rt);
    assert!(!named(&rt, &send_now, "Send now"), "{:?}", words(&rt));
    assert!(!named(&rt, &model, "Model"), "{:?}", words(&rt));

    let (mut rt, agent) = super::chat_keys::waiting();
    super::chat_shortcuts::give_a_model(&mut rt, &agent);
    focus_message_box(&mut rt);
    // The window is too narrow for every key, so the model is looked for
    // among the keys the bar is given rather than those it has room for.
    assert!(named(&rt, &send_now, "Send now"), "{:?}", words(&rt));
    let hints = crate::chat::shortcuts::hints(
        &crate::state::InWindow::new(&rt.state, crate::state::FIRST),
        2,
        &agent,
    );
    assert!(
        hints
            .iter()
            .any(|&(key, what)| key == model && what == "Model"),
        "{hints:?}"
    );
}

#[test]
fn typing_keys_name_quote_only_while_it_has_something_to_take() {
    let (mut rt, agent) = recorded_chat();
    super::chat_shortcuts::only_mine(&mut rt, &agent);
    focus_message_box(&mut rt);
    assert!(
        !words(&rt).contains(&"Quote".to_owned()),
        "{:?}",
        words(&rt)
    );
    let path = rt
        .elements()
        .into_iter()
        .find(|e| e.text.as_deref() == Some(super::chat_shortcuts::MINE))
        .expect("the person's message is drawn")
        .path;
    rt.update(move |_, tx| tx.select_text(path, 8..13));
    settle(&mut rt, 2);
    assert!(words(&rt).contains(&"Quote".to_owned()), "{:?}", words(&rt));
}

#[test]
fn status_bar_names_chat_detail_keys_while_the_overlay_holds_focus() {
    let mut rt = wide_window();
    focus(&mut rt, Component::is_chat);
    press_text(&mut rt, "d");
    settle(&mut rt, 3);
    let actual = words(&rt);
    for (_, action) in alfonso_core::pane_keys::CHAT_DETAIL {
        assert!(
            actual.iter().any(|word| word == action),
            "missing {action}: {actual:?}"
        );
    }
    press_key(&mut rt, Key::Escape);
    settle(&mut rt, 3);
    assert!(words(&rt).contains(&"Chat settings".to_owned()));
}

#[test]
fn status_bar_without_a_focused_pane_names_only_window_keys() {
    let rt = wide_window();
    assert_eq!(keyboard_at(&rt), None);
    assert_eq!(words(&rt), window_words());
}

#[test]
fn the_status_bar_follows_a_transport_drop_and_restore() {
    use subc_client_rs::ConnectionState;

    let mut rt = wide_window();
    rt.update(|s, _| {
        *s.data.link = Link::Connected {
            modules: 2,
            ready: 2,
        }
    });
    let says = |rt: &mut Runtime<App>, words| {
        settle(rt, 2);
        let elements = rt.elements();
        let link = keyed(&elements, "link");
        assert_eq!(link.label.as_deref(), Some(words));
        assert!(
            elements
                .iter()
                .any(|e| inside(link, e) && e.text.as_deref() == Some(words))
        );
    };
    says(&mut rt, "Checking 2 modules");
    rt.update(|s, _| {
        crate::source::connection::connection_changed(&mut s.data, ConnectionState::Dropped)
    });
    says(&mut rt, "No link to CortexKit");
    rt.update(|s, _| {
        crate::source::connection::connection_changed(
            &mut s.data,
            ConnectionState::Restored { epoch: 2 },
        )
    });
    // A drop and restore is how a restart of Subconscious looks from here.
    says(&mut rt, "Modules restarting · 2 modules");
}

#[test]
fn the_artifacts_reader_status_bar_names_note_keys_only_on_a_review() {
    let mut rt = wide_window();
    let check = |rt: &mut Runtime<App>, review: bool| {
        focus(rt, |c| c == Component::Reader);
        let shown = words(rt);
        for (key, action) in [
            ("v", "Version"),
            ("c", "The file or its changes"),
            ("n p", "Next or previous note"),
            (RETURN, "Reply"),
            ("d", "Done"),
            ("f", "Won’t fix"),
            ("o", "Reopen"),
        ] {
            assert_eq!(
                shown.windows(2).any(|pair| pair == [key, action]),
                review,
                "wrong hint for {action}: {shown:?}"
            );
        }
        // Only a review takes a key besides scrolling, so nothing else is
        // named for a stored file.
        assert!(!shown.iter().any(|text| text == "Next or previous change"));
        assert!(shown.iter().any(|text| text == "Scroll"), "{shown:?}");
    };
    rt.update(|s, _| crate::reader_scene(s, "rv_documents_newer"));
    check(&mut rt, true);
    rt.update(|s, _| {
        let key = crate::panes::artifacts::place_key(s, crate::state::FIRST);
        s.windows
            .first_mut()
            .panes
            .artifacts
            .pick(&key, "art_scene_document");
    });
    check(&mut rt, false);
    rt.update(|s, _| {
        *s.data.artifacts = Default::default();
        crate::reader_empty_scene(s);
    });
    check(&mut rt, false);
}

/// On a review, the reader names `u` while the note its keys reach has a
/// state waiting, and the send chord while the person has drafts to send.
#[test]
fn the_reader_names_undo_on_a_waiting_mark_and_send_while_drafts_wait() {
    let send = if cfg!(target_os = "macos") {
        "\u{2318}Return"
    } else {
        "Ctrl+Enter"
    };
    let mut rt = wide_window();
    rt.update(|s, _| crate::reader_scene(s, "rv_documents_newer"));
    settle(&mut rt, 3);
    focus(&mut rt, |c| c == Component::Reader);
    let named = |rt: &Runtime<App>, key: &str, action: &str| {
        words(rt).windows(2).any(|pair| pair == [key, action])
    };
    assert!(!named(&rt, "u", "Undo"), "{:?}", words(&rt));
    assert!(!named(&rt, send, "Send"), "nothing waits yet");
    press_text(&mut rt, "d");
    settle(&mut rt, 2);
    assert!(named(&rt, "u", "Undo"), "{:?}", words(&rt));
    assert!(named(&rt, send, "Send"), "{:?}", words(&rt));
    // The next note has no mark waiting, but the first one's still goes.
    press_text(&mut rt, "n");
    settle(&mut rt, 2);
    assert!(!named(&rt, "u", "Undo"), "{:?}", words(&rt));
    assert!(named(&rt, send, "Send"));
    press_text(&mut rt, "p");
    press_text(&mut rt, "u");
    settle(&mut rt, 2);
    assert!(!named(&rt, "u", "Undo"), "{:?}", words(&rt));
    assert!(!named(&rt, send, "Send"), "Undo left nothing to send");
}

#[test]
fn the_step_log_names_only_its_supported_pane_keys_and_rests_without_a_frame() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let mut rt = window_of((1728., 1080.));
    let wakes = Arc::new(AtomicUsize::new(0));
    let observed = wakes.clone();
    rt.update(|s, _| {
        crate::live_step_log_scene(s, None);
        s.test_poll_waker = Some(Arc::new(move || {
            observed.fetch_add(1, Ordering::Relaxed);
        }));
    });
    let expected = [
        "↑↓",
        "Step",
        RETURN,
        "Open step",
        if cfg!(target_os = "macos") {
            "⌥⌘C"
        } else {
            "Ctrl+Alt+C"
        },
        "Copy message id",
    ];
    settle(&mut rt, 3);
    focus(&mut rt, |c| c == Component::StepLog);
    let named = words(&rt);
    assert_eq!(&named[1..1 + expected.len()], &expected[..]);
    assert_eq!(&named[1 + expected.len()..], window_words());
    assert_eq!(rt.wake_deadline(), None, "the step log at rest");
    let settled = wakes.load(Ordering::Relaxed);
    settle(&mut rt, 6);
    assert_eq!(rt.wake_deadline(), None, "the step log at rest");
    assert_eq!(
        wakes.load(Ordering::Relaxed),
        settled,
        "the step log asked to poll at rest"
    );
}

#[test]
fn status_bar_uses_core_pane_letters_until_they_are_dismissed() {
    let mut rt = wide_window();
    focus(&mut rt, |c| c == Component::Board);
    let before = words(&rt);
    press_text(&mut rt, "g");
    let expected = status_keys(StatusMode::PickPane, None, MOD);
    let expected: Vec<_> = expected
        .caption
        .into_iter()
        .chain(
            expected
                .hints
                .into_iter()
                .flat_map(|(key, action)| [key, action.into()]),
        )
        .collect();
    assert_eq!(words(&rt), expected);
    press_key(&mut rt, Key::Escape);
    assert_eq!(words(&rt), before);
}

#[test]
fn status_bar_caption_and_keys_follow_tab_to_the_next_pane() {
    let mut rt = wide_window();
    let panes = rt.state.view_of(crate::state::FIRST).root.panes();
    let board = panes
        .iter()
        .position(|(_, c)| *c == Component::Board)
        .unwrap();
    let (next_pane, next_component) = panes[(board + 1) % panes.len()];
    assert_eq!(next_component, Component::Cache);
    focus(&mut rt, |c| c == Component::Board);
    let before: Vec<_> = [
        "BOARD",
        "↑↓",
        "Lane",
        RETURN,
        "Open or fold",
        "f",
        "Finished items",
    ]
    .map(str::to_string)
    .into_iter()
    .chain(window_words())
    .collect();
    assert_eq!(words(&rt), before);
    press_key(&mut rt, Key::Tab);
    assert_eq!(keyboard_at(&rt), Some(pane_key(next_pane)));
    let after: Vec<_> = [
        "CACHE",
        "←→",
        "Step",
        "↑↓",
        "Turn",
        RETURN,
        "Open or fold",
        "+ −",
        "Zoom",
        "Home End",
        "First or last",
    ]
    .map(str::to_string)
    .into_iter()
    .chain(window_words())
    .collect();
    assert_eq!(words(&rt), after);
}

#[test]
fn status_bar_names_the_computers_keys_this_app_answers() {
    let mut rt = wide_window();
    // Pair has a shortcut. Only the button can start unpairing.
    rt.update(|s, _| s.show_view_keyed("Computers"));
    settle(&mut rt, 2);
    focus(&mut rt, |c| c == Component::Computers);
    let words = words(&rt);
    assert!(words.windows(2).any(|pair| pair == ["p", "Pair"]));
    assert!(!words.iter().any(|word| word == "Unpair"));
    assert!(
        words
            .windows(2)
            .any(|pair| pair == ["e", "Removed computers"])
    );
    // One key opens a row and saves, and its two hints call it the same.
    for action in ["Open or close", "Save when ready"] {
        assert!(
            words.windows(2).any(|pair| pair == [RETURN, action]),
            "{action}: {words:?}"
        );
    }
}

fn assert_whole(el: &ElementInfo, bounds @ [x, y, w, h]: [f32; 4], message: &str) {
    let [ex, ey, ew, eh] = el.rect;
    let epsilon = 0.01;
    assert!(
        ex >= x - epsilon
            && ey >= y - epsilon
            && ex + ew <= x + w + epsilon
            && ey + eh <= y + h + epsilon
            && !el.text_cut
            && el
                .rect
                .into_iter()
                .zip(el.visible)
                .all(|(a, b)| (a - b).abs() < epsilon),
        "{message}: {} ({:?}, visible {:?}) outside {bounds:?}",
        el.path,
        el.rect,
        el.visible,
    );
}

#[test]
fn analytics_hints_follow_the_keys_available_on_budgets() {
    let mut rt = wide_window();
    rt.update(|s, _| s.show_view_keyed("Analytics"));
    settle(&mut rt, 2);
    focus(&mut rt, |c| c == Component::Analytics);
    press_text(&mut rt, "6");
    assert_eq!(
        rt.state.data.analytics.tab,
        alfonso_core::analytics::Tab::Budgets
    );
    let on_budgets = words(&rt);
    assert!(
        on_budgets.windows(2).any(|p| p == ["Tab", "Next control"]),
        "{on_budgets:?}"
    );
    assert!(on_budgets.windows(2).any(|p| p == ["1 2 3 4 5 6", "Tab"]));
    for wrong in ["Rows and cells", "Open span", "Next pane"] {
        assert!(!on_budgets.iter().any(|s| s == wrong), "{on_budgets:?}");
    }
    press_text(&mut rt, "3");
    assert_eq!(
        rt.state.data.analytics.tab,
        alfonso_core::analytics::Tab::Runs
    );
    let runs = words(&rt);
    assert!(runs.windows(2).any(|p| p == ["↑↓", "Run"]), "{runs:?}");
    assert!(runs.windows(2).any(|p| p == ["f", "Filters"]), "{runs:?}");
    assert!(!on_budgets.windows(2).any(|p| p == ["f", "Filters"]));
    assert!(runs.windows(2).any(|p| p == ["1 2 3 4 5 6", "Tab"]));
    assert!(
        !runs
            .iter()
            .any(|s| s == "Rows and cells" || s == "Next control")
    );
    press_text(&mut rt, "1");
    let overview = words(&rt);
    assert!(overview.iter().any(|s| s == "Rows and cells"));
    assert!(overview.windows(2).any(|p| p == ["1 2 3 4 5 6", "Tab"]));
    assert!(!overview.iter().any(|s| s == "Next control"));
}

#[test]
fn a_blocked_explore_transfer_offers_neither_filters_nor_run_navigation() {
    use alfonso_core::analytics::runs::transfer;
    use alfonso_core::wire::analytics::report::Grouping;
    let mut rt = wide_window();
    rt.update(|s, _| s.show_view_keyed("Analytics"));
    settle(&mut rt, 2);
    focus(&mut rt, |c| c == Component::Analytics);
    press_text(&mut rt, "3");
    assert!(words(&rt).windows(2).any(|p| p == ["f", "Filters"]));
    rt.update(|s, _| {
        let entry = transfer::show_runs(&[(Grouping::Harness, Some("pi".into()))], &[]);
        assert!(entry.is_err());
        crate::source::runs_tab::edit(s, s.windows.first_id(), |window| window.enter(entry, None));
    });
    settle(&mut rt, 3);
    let blocked = words(&rt);
    assert!(blocked.windows(2).any(|p| p == ["1 2 3 4 5 6", "Tab"]));
    for hint in [["f", "Filters"], ["↑↓", "Run"]] {
        assert!(!blocked.windows(2).any(|p| p == hint), "{blocked:?}");
    }
    rt.update(|s, _| {
        crate::source::runs_tab::edit(s, s.windows.first_id(), |window| window.clear_filters())
    });
    settle(&mut rt, 3);
    assert!(words(&rt).windows(2).any(|p| p == ["f", "Filters"]));
}

#[test]
fn status_bar_at_760_points_shows_only_whole_hints_and_keeps_the_connection_whole() {
    let mut rt = window_of((760., 600.));
    rt.update(|s, _| {
        s.show_view_keyed("Analytics");
        *s.data.link = Link::Connected {
            modules: 27,
            ready: 27,
        };
    });
    settle(&mut rt, 2);
    focus(&mut rt, |c| c == Component::Analytics);
    let elements = rt.elements();
    let bar = keyed(&elements, "status");
    let strip = keyed(&elements, "status-keys");
    let mut shown = 0;
    let mut hidden = 0;
    for hint in elements.iter().filter(|el| {
        el.key
            .as_deref()
            .is_some_and(|key| key.starts_with("status-hint-"))
    }) {
        if visible(hint) {
            assert_whole(hint, strip.rect, "a hint is cut at the status bar edge");
            for text in elements
                .iter()
                .filter(|el| inside(hint, el) && el.text.is_some())
            {
                assert_whole(text, hint.rect, "a visible hint's words must be whole");
            }
            shown += 1;
        } else {
            hidden += 1;
        }
    }
    assert!(
        shown > 0 && hidden > 0,
        "the window must show some hints and run out of room for others"
    );
    for section in ["link", "source"] {
        let section = keyed(&elements, section);
        assert_whole(
            section,
            bar.rect,
            "the right side of the bar must keep its place",
        );
        assert!(section.rect[0] >= strip.rect[0] + strip.rect[2]);
        let text = elements
            .iter()
            .filter(|el| inside(section, el))
            .find(|el| el.text.is_some())
            .unwrap();
        assert_whole(
            text,
            section.rect,
            "the connection and source words must be whole",
        );
    }
}

/// While the person writes in a room, a letter is text rather than one of the
/// room's shortcuts, and Tab doesn't leave the box. The bar then names the
/// keys that work there, as it does for a chat.
#[test]
fn status_bar_names_the_typing_keys_in_a_rooms_message_box() {
    let mut rt = wide_window();
    rt.update(|s, _| {
        crate::live_room_posts_readings(s);
        crate::pane_alone(s, Component::Room);
    });
    settle(&mut rt, 4);
    let pane = focus(&mut rt, |c| c == Component::Room);
    let letters = words(&rt);
    assert!(
        letters.iter().any(|word| word == "Agree"),
        "the pane's own letters: {letters:?}"
    );
    press_key(&mut rt, Key::Enter);
    settle(&mut rt, 3);
    assert_ne!(keyboard_at(&rt), Some(pane_key(pane)), "the box has it now");
    let command = format!("{MOD}K");
    let fonso = format!("{MOD}1–9");
    let new_line = format!("Shift+{RETURN}");
    let typing = [
        "ROOM",
        RETURN,
        "Post",
        new_line.as_str(),
        "New line",
        "@",
        "Name a Fonso",
        "Esc",
        "Leave the box",
        command.as_str(),
        "Commands",
        fonso.as_str(),
        "Fonso",
    ];
    assert_eq!(words(&rt), typing);
    press_text(&mut rt, "a");
    assert_eq!(words(&rt), typing, "a letter types and changes nothing");
    press_key(&mut rt, Key::Escape);
    settle(&mut rt, 3);
    assert_eq!(keyboard_at(&rt), Some(pane_key(pane)));
    assert_eq!(words(&rt), letters);
}

/// Tab goes from control to control on these two pages, so the bar doesn't
/// promise the next pane.
#[test]
fn status_bar_says_where_tab_goes_in_sign_ins_and_settings() {
    for (page, component) in [
        (crate::panes::sign_ins::TITLE, Component::SignIns),
        (crate::views::SETTINGS_PLACE, Component::Settings),
    ] {
        let mut rt = wide_window();
        rt.update(move |s, _| s.show_view_keyed(page));
        settle(&mut rt, 4);
        let pane = focus(&mut rt, |c| c == component);
        let said = words(&rt);
        let tab = said.iter().position(|word| word.starts_with("Tab"));
        let tab = tab.unwrap_or_else(|| panic!("{page}: {said:?}"));
        assert_eq!(said[tab], "Tab Shift+Tab", "{page}");
        assert_eq!(said[tab + 1], "Next or previous control", "{page}");
        assert!(!said.iter().any(|word| word == "Next pane"), "{page}");
        press_key(&mut rt, Key::Tab);
        settle(&mut rt, 3);
        let at = keyboard_at(&rt).unwrap();
        assert_ne!(at, pane_key(pane), "{page}: Tab moved to a control");
        assert!(!at.starts_with("pane-"), "{page}: {at}");
    }
}
