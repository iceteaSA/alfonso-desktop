use super::*;
use alfonso_core::gate::Operation;
use alfonso_core::wire::outbox::{SendState, Upload};

use crate::chat::composer::words_key;
use crate::chat::scenes::{give_page, quote_page};
use crate::quote_box::Draft;

const PANE: u64 = 2;
const REPLY: &str = "Build passed. 1,651 tests";

pub(super) fn put_page(s: &mut App, agent: &str) {
    give_page(s, agent, &quote_page(), Level::Conversation);
}

pub(super) fn chat_window(size: (f32, f32)) -> (Runtime<App>, String) {
    let mut rt = window_of(size);
    let agent = crate::rail::order(&rt.state.model, None)[0].id.clone();
    rt.update(|s, tx| {
        s.show_alone(agent.clone());
        put_page(s, &agent);
        tx.focus(pane_key(PANE), false);
    });
    settle(&mut rt, 3);
    (rt, agent)
}

/// The message box's fields as the first window edits them.
fn draft<'a>(rt: &'a Runtime<App>, agent: &str) -> &'a Draft {
    &rt.state
        .chat_editor(crate::state::FIRST, agent)
        .unwrap()
        .editor
        .draft
}

fn reply(rt: &Runtime<App>) -> rune::ElementInfo {
    rt.elements()
        .into_iter()
        .find(|e| {
            e.text
                .as_deref()
                .is_some_and(|text| text.starts_with("Build passed."))
        })
        .expect("the recorded chat reply is drawn")
}

#[test]
fn letters_after_click_in_chat_go_to_the_draft() {
    use crate::state::FIRST;
    use crate::views::{Component, Node};

    for initial in ["", "Existing draft: "] {
        for (case, words) in AFTER_CLICK_WORDS.into_iter().enumerate() {
            let (mut rt, agent) = chat_window((1100., 900.));
            rt.update(|s, tx| {
                s.set_shown_root(Node::Group {
                    id: 1,
                    agent: agent.clone(),
                    root: Box::new(Node::Pane {
                        id: PANE,
                        component: Component::Chat,
                        tabs: vec![Component::Chat, Component::Work],
                        chat_detail: None,
                    }),
                });
                s.chat_sends = Some(Vec::new());
                tx.blur();
            });
            settle(&mut rt, 3);
            if !initial.is_empty() {
                focus_message_box(&mut rt);
                press_text(&mut rt, initial);
                press_key(&mut rt, Key::Home);
                press_key(&mut rt, Key::Escape);
            } else {
                press_key(&mut rt, Key::Tab);
            }
            assert_eq!(keyboard_at(&rt), Some(pane_key(PANE)));
            let tree = rt.state.view_of(FIRST).root.clone();
            let [x, y, _, _] = rect_of(&rt, &pane_key(PANE)).unwrap();
            let at = match case {
                1 => [x + 12., y + 14., 0., 0.],
                2 => [x + 12., reply(&rt).rect[1], 0., 0.],
                _ => reply(&rt).rect,
            };
            click(&mut rt, at);
            assert_eq!(keyboard_at(&rt), Some(pane_key(PANE)));
            type_without_a_frame(&mut rt, words);
            assert_eq!(draft(&rt, &agent).after.text, format!("{initial}{words}"));
            assert!(draft(&rt, &agent).quotes.is_empty());
            assert!(focused_editor(&rt, &words_key(PANE, &agent)));
            assert_eq!(rt.state.view_of(FIRST).root, tree);
            assert!(!rt.state.windows.first().layout.on);
            assert!(rt.state.windows.first().dialog.is_none());
            assert!(rt.state.chat_sends.as_ref().unwrap().is_empty());
        }
    }
}

fn third_sign_after_click(first: &str, rest: &str, expected: &str) {
    use crate::state::FIRST;

    let (mut rt, agent) = chat_window((1100., 900.));
    let page = rt.state.view_of(FIRST).root.clone();
    let at = reply(&rt).rect;
    click(&mut rt, at);
    assert_eq!(keyboard_at(&rt), Some(pane_key(PANE)));
    rt.key(KeyEvent {
        key: Key::Text(first.into()),
        mods: Mods {
            alt: true,
            ctrl: !cfg!(target_os = "macos"),
            ..Mods::default()
        },
    });
    type_without_a_frame(&mut rt, rest);
    assert_eq!(draft(&rt, &agent).after.text, expected);
    assert_eq!(rt.state.view_of(FIRST).root, page);
    assert!(focused_editor(&rt, &words_key(PANE, &agent)));
}

#[test]
fn letters_after_click_keep_the_at_sign_from_a_third_sign_key() {
    third_sign_after_click("@", "Name", "@Name");
}

#[test]
fn letters_after_click_keep_the_bracket_from_a_third_sign_key() {
    third_sign_after_click("[", "", "[");
}

#[test]
fn letters_after_click_in_work_can_cycle_through_chat() {
    use crate::state::FIRST;
    use crate::views::{Component, Node};

    let (mut rt, agent) = chat_window((1100., 900.));
    rt.update(|s, _| {
        s.set_shown_root(Node::Group {
            id: 1,
            agent: agent.clone(),
            root: Box::new(Node::Pane {
                id: PANE,
                component: Component::Work,
                tabs: vec![Component::Work, Component::Chat],
                chat_detail: None,
            }),
        });
    });
    settle(&mut rt, 3);
    let [x, y, _, _] = rect_of(&rt, &pane_key(PANE)).unwrap();
    click(&mut rt, [x + 12., y + 14., 0., 0.]);
    assert_eq!(keyboard_at(&rt), Some(pane_key(PANE)));
    press_text(&mut rt, "t");
    let tab = |rt: &Runtime<App>| rt.state.view_of(FIRST).root.pane_tabs(PANE).unwrap().0;
    assert_eq!(tab(&rt), Component::Chat);
    press_text(&mut rt, "t");
    assert!(rt.state.composer(&agent).unwrap().draft.text.is_empty());
    assert_eq!(tab(&rt), Component::Work);
}

#[test]
fn letters_after_click_and_escape_are_commands_again() {
    let (mut rt, agent) = chat_window((1100., 900.));
    let at = reply(&rt).rect;
    click(&mut rt, at);
    press_key(&mut rt, Key::Escape);
    assert_eq!(keyboard_at(&rt), Some(pane_key(PANE)));
    press_text(&mut rt, "q");
    assert_eq!(draft(&rt, &agent).quotes.len(), 1);
    assert!(draft(&rt, &agent).after.text.is_empty());
}

#[test]
fn letters_after_click_selecting_text_keep_copy_and_then_type() {
    let (mut rt, agent) = chat_window((1100., 900.));
    let at = reply(&rt).rect;
    click(&mut rt, at);
    click(&mut rt, at);
    let selected = rt
        .selection()
        .expect("double click selects a word")
        .text()
        .to_owned();
    let clipboard = rune::clipboard::memory();
    rt.use_clipboard(&clipboard);
    press_with(
        &mut rt,
        Key::Command('c'),
        Mods {
            cmd: true,
            ctrl: !cfg!(target_os = "macos"),
            logo: cfg!(target_os = "macos"),
            ..Mods::default()
        },
    );
    assert_eq!(clipboard.content().unwrap().text(), selected);
    assert_eq!(rt.selection().unwrap().text(), selected);
    press_text(&mut rt, "q");
    assert_eq!(draft(&rt, &agent).after.text, "q");
    assert!(draft(&rt, &agent).quotes.is_empty());
    assert!(rt.selection().is_none());

    press_with(
        &mut rt,
        Key::Command('z'),
        Mods {
            cmd: true,
            ctrl: !cfg!(target_os = "macos"),
            logo: cfg!(target_os = "macos"),
            ..Mods::default()
        },
    );
    assert_eq!(draft(&rt, &agent).after.text, "");
}

#[test]
fn letters_after_click_do_not_promote_a_waiting_send() {
    let (mut rt, agent) = super::chat_keys::waiting();
    let [x, y, _, _] = rect_of(&rt, &pane_key(PANE)).unwrap();
    click(&mut rt, [x + 12., y + 14., 0., 0.]);
    assert_eq!(keyboard_at(&rt), Some(pane_key(PANE)));
    *rt.state.windows.first_mut().gate = Gate::settled(crate::gate::now(&rt.state));
    queue_physical_key(&mut rt, Key::Text("s".into()).into(), true, false);
    type_without_a_frame(&mut rt, "o what");
    assert_eq!(draft(&rt, &agent).after.text, "so what");
    assert!(super::chat_keys::promotions(&rt).is_empty());
}

#[test]
fn letters_after_click_then_an_arrow_or_escape_are_chat_commands() {
    let (mut rt, agent) = chat_window((1100., 900.));
    let at = reply(&rt).rect;
    click(&mut rt, at);
    press_key(&mut rt, Key::Up);
    press_text(&mut rt, "q");
    assert_eq!(draft(&rt, &agent).quotes[0].quote, REPLY);
    assert_eq!(draft(&rt, &agent).after.text, "");

    let field = rect_of(&rt, &words_key(PANE, &agent)).unwrap();
    click(&mut rt, field);
    assert!(focused_editor(&rt, &words_key(PANE, &agent)));
    press_key(&mut rt, Key::Escape);
    assert_eq!(keyboard_at(&rt), Some(pane_key(PANE)));
    press_text(&mut rt, "q");
    assert_eq!(draft(&rt, &agent).quotes.len(), 2);
}

#[test]
fn letters_after_tab_still_change_chat_level_layout_and_tab() {
    use crate::state::FIRST;
    use crate::views::{Component, Node};

    let (mut rt, agent) = chat_window((1100., 900.));
    rt.update(|s, tx| {
        s.set_shown_root(Node::Group {
            id: 1,
            agent: agent.clone(),
            root: Box::new(Node::Pane {
                id: PANE,
                component: Component::Chat,
                tabs: vec![Component::Chat, Component::Work],
                chat_detail: None,
            }),
        });
        tx.blur();
    });
    settle(&mut rt, 3);
    press_key(&mut rt, Key::Tab);
    assert_eq!(keyboard_at(&rt), Some(pane_key(PANE)));
    let get_level = |rt: &Runtime<App>| rt.state.chat_reader(FIRST, PANE, &agent).unwrap().level;
    press_text(&mut rt, "1");
    assert_eq!(get_level(&rt), Level::Conversation);
    press_text(&mut rt, "2");
    assert_eq!(get_level(&rt), Level::Activity);
    press_text(&mut rt, "w");
    assert!(rt.state.windows.first().layout.on);
    let [x, y, _, _] = rect_of(&rt, &pane_key(PANE)).unwrap();
    click(&mut rt, [x + 12., y + 56., 0., 0.]);
    press_text(&mut rt, "w");
    assert!(!rt.state.windows.first().layout.on);
    press_key(&mut rt, Key::Tab);
    press_text(&mut rt, "t");
    assert_eq!(
        rt.state.view_of(FIRST).root.pane_tabs(PANE).unwrap().0,
        Component::Work
    );
}

fn focused_inside(rt: &Runtime<App>, key: &str) -> bool {
    rt.elements()
        .iter()
        .any(|e| e.focused && e.path.contains(key))
}

fn quote(rt: &mut Runtime<App>) {
    rt.update(|_, tx| tx.focus(pane_key(PANE), false));
    rt.frame(0.);
    press_text(rt, "q");
}

#[test]
fn q_quotes_the_newest_held_reply_at_every_level_and_exports_its_display_tag() {
    for level in Level::ALL {
        let (mut rt, agent) = chat_window((1100., 900.));
        rt.update(|s, _| s.chat_pick(crate::state::FIRST, &agent, level));
        settle(&mut rt, 3);
        quote(&mut rt);
        assert_eq!(draft(&rt, &agent).quotes[0].quote, REPLY, "{level:?}");
        assert!(rect_of(&rt, "chat-quote-0").is_some());
    }
}

#[test]
fn q_quotes_the_selected_words_instead_of_the_newest_reply() {
    let (mut rt, agent) = chat_window((1100., 900.));
    let path = rt
        .elements()
        .into_iter()
        .find(|e| {
            e.text
                .as_deref()
                .is_some_and(|text| text.starts_with("Build passed."))
        })
        .expect("recorded reply is drawn")
        .path;
    rt.update(move |_, tx| tx.select_text(path, 6..12));
    settle(&mut rt, 2);
    assert_eq!(keyboard_at(&rt), Some(pane_key(PANE)));
    press_text(&mut rt, "q");
    assert_eq!(draft(&rt, &agent).quotes[0].quote, "passed");
}

#[test]
fn task_boxes_in_a_chat_reply_are_not_controls() {
    let (mut rt, agent) = chat_window((1100., 900.));
    let mut page = quote_page();
    let messages = page["messages"].as_array_mut().unwrap().iter_mut();
    let mut parts = messages.flat_map(|message| message["parts"].as_array_mut().unwrap());
    let reply = parts.find(|part| part["type"] == "message");
    reply.expect("the recorded page has a reply")["text"] =
        "- [ ] Bring the seeds.\n- [~] Water the north bed.\n- [x] Mark the rows.".into();
    rt.update(|s, tx| {
        give_page(s, &agent, &page, Level::Conversation);
        tx.scroll_to_bottom_instant("chat-2");
    });
    settle(&mut rt, 4);
    drop(crate::gate::take_attempted());
    for label in ["Bring the seeds.", "Water the north bed.", "Mark the rows."] {
        let task = |rt: &Runtime<App>| {
            rt.elements()
                .into_iter()
                .find(|e| {
                    e.role == "checkbox"
                        && e.label.as_deref() == Some(label)
                        && e.path.contains("/said-")
                })
                .unwrap_or_else(|| panic!("the reply did not draw a checkbox for {label}"))
        };
        let row = task(&rt);
        assert!(
            !row.focusable,
            "a reply task must not be a Tab stop: {label}"
        );
        let mark = |rt: &Runtime<App>| {
            rt.elements()
                .into_iter()
                .find(|e| e.path == format!("{}/control", row.path))
                .expect("the task's box is drawn")
        };
        let before = mark(&rt);
        click(&mut rt, before.rect);
        assert!(!task(&rt).focused);
        press_key(&mut rt, Key::Text(" ".into()));
        press_key(&mut rt, Key::Enter);
        assert_eq!(mark(&rt).fill, before.fill, "task changed: {label}");
    }
    assert!(crate::gate::take_attempted().is_empty());
}

#[test]
fn keyboard_selection_is_used_by_chat_copy_and_each_quote_control() {
    for control in ["q", "menu", "middle click"] {
        let (mut rt, agent) = chat_window((1100., 900.));
        let reply = reply(&rt);
        rt.update(|_, tx| tx.select_text(reply.path, 6..11));
        settle(&mut rt, 2);
        assert_eq!(rt.selection().unwrap().text(), "passe");
        press_with(
            &mut rt,
            Key::Right,
            Mods {
                shift: true,
                ..Mods::default()
            },
        );
        assert_eq!(rt.selection().unwrap().text(), "passed");

        let clipboard = rune::clipboard::memory();
        rt.use_clipboard(&clipboard);
        press_with(
            &mut rt,
            Key::Command('c'),
            Mods {
                cmd: true,
                ..Mods::default()
            },
        );
        assert_eq!(clipboard.content().unwrap().text(), "passed");
        match control {
            "q" => press_text(&mut rt, "q"),
            "menu" => {
                menus::secondary(&mut rt, reply.rect);
                menus::pick(&mut rt, "Quote");
            }
            _ => middle(&mut rt, reply.rect),
        }
        assert_eq!(draft(&rt, &agent).quotes[0].quote, "passed", "{control}");
    }
}

#[test]
fn selected_chat_prose_copies_only_in_a_writable_window() {
    for (look_only, expected) in [(false, "passed"), (true, "unchanged")] {
        let (mut rt, _) = chat_window((1100., 900.));
        let path = reply(&rt).path;
        let clipboard = rune::clipboard::memory();
        clipboard.set_text("unchanged");
        let revision = clipboard.revision();
        rt.use_clipboard(&clipboard);
        rt.update(move |s, tx| {
            if look_only {
                s.windows.get_mut(tx.window_key()).gate.look_only();
            }
            tx.select_text(path, 6..12);
        });
        settle(&mut rt, 2);
        assert_eq!(rt.state.windows.first().gate.looks_only(), look_only);
        assert_eq!(rt.selection().unwrap().text(), "passed");

        press_with(
            &mut rt,
            Key::Command('c'),
            Mods {
                cmd: true,
                ctrl: !cfg!(target_os = "macos"),
                logo: cfg!(target_os = "macos"),
                ..Mods::default()
            },
        );
        assert_eq!(
            clipboard.content().unwrap().text(),
            expected,
            "selected-prose Copy with look_only={look_only}"
        );
        assert_eq!(clipboard.revision() == revision, look_only);
    }
}

#[test]
fn middle_click_quotes_only_selected_chat_words_and_not_in_a_recorded_chat() {
    let (mut rt, agent) = chat_window((1100., 900.));
    let reply = "Did the build pass?";
    let message = menus::words(&rt, reply);
    middle(&mut rt, message.rect);
    assert!(draft(&rt, &agent).quotes.is_empty());
    let path = message.path;
    rt.update(move |_, tx| tx.select_text(path, 8..13));
    settle(&mut rt, 2);
    middle(&mut rt, message.rect);
    assert_eq!(draft(&rt, &agent).quotes[0].quote, "build");
    assert!(rect_of(&rt, "chat-quote-0").is_some());
    rt.update(|s, _| {
        let chat = s.data.chat_of(&agent).unwrap();
        crate::shown::Shown::apply(&mut s.chats_beside.recorded, |held| held.insert(chat));
    });
    settle(&mut rt, 3);
    let message = menus::words(&rt, reply);
    let path = message.path;
    rt.update(move |_, tx| tx.select_text(path, 8..13));
    settle(&mut rt, 2);
    middle(&mut rt, message.rect);
    assert_eq!(draft(&rt, &agent).quotes.len(), 1);
}

#[test]
fn q_is_a_letter_inside_a_chat_message_field() {
    let (mut rt, agent) = chat_window((1100., 900.));
    press_return(&mut rt, false);
    assert!(focused_inside(&rt, &words_key(PANE, &agent)));
    press_text(&mut rt, "q");
    assert!(
        draft(&rt, &agent).quotes.is_empty(),
        "typing q staged a quote"
    );
    assert_eq!(draft(&rt, &agent).after.text, "q");
    assert!(rect_of(&rt, "chat-quote-0").is_none());
}

#[test]
fn quoting_moves_the_words_above_each_quote_and_leaves_the_caret_below() {
    let (mut rt, agent) = chat_window((1100., 900.));
    press_return(&mut rt, false);
    press_text(&mut rt, "Earlier words");
    press_key(&mut rt, Key::Escape);
    press_text(&mut rt, "q");
    assert!(focused_inside(&rt, &words_key(PANE, &agent)));
    assert!(draft(&rt, &agent).after.text.is_empty());
    press_text(&mut rt, "First comment");
    press_key(&mut rt, Key::Escape);
    press_text(&mut rt, "q");
    assert!(focused_inside(&rt, &words_key(PANE, &agent)));
    press_text(&mut rt, "Second comment");
    let draft = draft(&rt, &agent);
    assert_eq!(draft.quotes[0].before.text, "Earlier words");
    assert_eq!(draft.quotes[1].before.text, "First comment");
    assert_eq!(draft.after.text, "Second comment");
    let y = |key| rect_of(&rt, key).unwrap()[1];
    assert!(y("chat-before-2-0") < y("chat-quote-0"));
    assert!(y("chat-quote-0") < y("chat-before-2-1"));
    assert!(y("chat-before-2-1") < y("chat-quote-1"));
    assert!(y("chat-quote-1") < y(&words_key(PANE, &agent)));
}

#[test]
fn chat_quote_edges_move_the_caret_and_only_a_fresh_empty_backspace_removes() {
    let (mut rt, agent) = chat_window((1100., 900.));
    quote(&mut rt);
    assert!(rect_of(&rt, "chat-before-2-0").is_none());
    press_key(&mut rt, Key::Up);
    assert!(focused_inside(&rt, "chat-before-2-0"));
    press_text(&mut rt, "Before");
    press_key(&mut rt, Key::Down);
    assert!(focused_inside(&rt, &words_key(PANE, &agent)));
    rt.repeat_key(KeyEvent {
        key: Key::Backspace,
        mods: Mods::default(),
    });
    rt.frame(0.);
    assert_eq!(draft(&rt, &agent).quotes.len(), 1);
    press_text(&mut rt, "x");
    press_key(&mut rt, Key::Backspace);
    press_key(&mut rt, Key::Backspace);
    assert_eq!(draft(&rt, &agent).quotes.len(), 1);
    press_key(&mut rt, Key::Backspace);
    assert!(draft(&rt, &agent).quotes.is_empty());
    assert_eq!(draft(&rt, &agent).after.text, "Before");
}

#[test]
fn pressing_remove_joins_the_two_fields_at_the_caret_and_keeps_other_quotes() {
    let (mut rt, agent) = chat_window((1100., 900.));
    press_return(&mut rt, false);
    press_text(&mut rt, "Before ");
    quote(&mut rt);
    press_text(&mut rt, "Between");
    quote(&mut rt);
    press_text(&mut rt, "After");
    let remove = rect_of(&rt, "chat-unquote-0").unwrap();
    click(&mut rt, remove);
    settle(&mut rt, 2);
    let draft = draft(&rt, &agent);
    assert_eq!(draft.quotes.len(), 1);
    assert_eq!(draft.quotes[0].before.text, "Before\n\nBetween");
    assert_eq!(draft.quotes[0].before.focus, "Before".len());
    assert!(focused_inside(&rt, "chat-before-2-0"));
    assert_eq!(draft.after.text, "After");
}

fn sending_chat() -> (Runtime<App>, String) {
    let (mut rt, agent) = chat_files::chat();
    rt.update(|s, tx| {
        put_page(s, &agent);
        s.chat_sends = Some(Vec::new());
        tx.focus(pane_key(PANE), false);
    });
    settle(&mut rt, 3);
    (rt, agent)
}

#[test]
fn return_sends_the_composed_quote_text_once_through_the_existing_chat_gate() {
    let (mut rt, agent) = sending_chat();
    press_return(&mut rt, false);
    press_text(&mut rt, "Earlier words");
    quote(&mut rt);
    press_text(&mut rt, "First comment");
    quote(&mut rt);
    press_text(&mut rt, "Second comment");
    let expected = "Earlier words\n\n> Build passed. 1,651 tests\n\nFirst comment\n\n> Build passed. 1,651 tests\n\nSecond comment";
    assert_eq!(draft(&rt, &agent).message(), expected);

    rt.update(|s, _| *s.windows.first_mut().gate = Gate::just_activated(crate::gate::now(s)));
    physical_return(&mut rt);
    assert!(rt.state.chat_sends.as_ref().unwrap().is_empty());
    assert_eq!(draft(&rt, &agent).quotes.len(), 2);

    rt.update(|s, _| *s.windows.first_mut().gate = Gate::settled(crate::gate::now(s)));
    physical_return(&mut rt);
    let sent = rt.state.chat_sends.as_ref().unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0].text, expected,
        "the send dropped or changed its quotes"
    );
    assert_eq!(sent[0].session, chat_files::SESSION);
    assert!(!sent[0].id.is_empty());
    assert_eq!(
        rt.state.chat_send_operations,
        [Operation {
            kind: "session.enqueue_user_message",
            target: chat_files::SESSION.into(),
            choice: expected.into(),
        }]
    );
    assert!(draft(&rt, &agent).quotes.is_empty());
    assert!(draft(&rt, &agent).after.text.is_empty());
    assert!(rect_of(&rt, "chat-quote-0").is_none());
    physical_return(&mut rt);
    assert_eq!(rt.state.chat_sends.as_ref().unwrap().len(), 1);
}

#[test]
fn edit_restores_the_refused_quote_as_markdown_below_the_current_draft() {
    let (mut rt, agent) = sending_chat();
    quote(&mut rt);
    press_text(&mut rt, "First comment");
    rt.update(|s, _| chat_files::stage(s, &agent, "first.txt"));
    settle(&mut rt, 2);
    physical_return(&mut rt);
    let id = chat_files::reply(
        &mut rt,
        SendState::HostRefused(Some("File unreadable".into())),
        vec![Upload::NotDone],
    );
    quote(&mut rt);
    press_text(&mut rt, "Already here");
    let edit = rect_of(&rt, &format!("sent-edit-{id}")).unwrap();
    click(&mut rt, edit);
    let draft = draft(&rt, &agent);
    assert_eq!(
        draft.quotes.len(),
        1,
        "Edit must not reconstruct the refused message's quote cards"
    );
    assert_eq!(draft.quotes[0].quote, REPLY);
    assert_eq!(
        draft.after.text,
        "Already here\n> Build passed. 1,651 tests\n\nFirst comment"
    );
    assert_eq!(
        rt.state.composer(&agent).unwrap().files.staged[0].name,
        "first.txt"
    );
    assert_eq!(rt.state.chat_sends.as_ref().unwrap().len(), 1);
}

#[test]
fn staged_files_and_shortcut_return_work_from_a_quoted_message() {
    let (mut rt, agent) = sending_chat();
    quote(&mut rt);
    rt.update(|s, _| chat_files::stage(s, &agent, "first.txt"));
    settle(&mut rt, 2);
    let file = rect_of(&rt, "chat-file-tray").unwrap();
    let quote_row = rect_of(&rt, "chat-quote-0").unwrap();
    assert!(file[1] + file[3] <= quote_row[1]);
    press_key(&mut rt, Key::Backspace);
    assert!(rt.state.composer(&agent).unwrap().files.staged.is_empty());
    assert_eq!(draft(&rt, &agent).quotes.len(), 1);
    press_key(&mut rt, Key::Up);
    press_text(&mut rt, "Opening");
    physical_return_with(&mut rt, input_keys::command_return().mods);
    let sends = rt.state.chat_sends.as_ref().unwrap();
    assert_eq!(sends.len(), 1);
    assert_eq!(sends[0].text, "Opening\n\n> Build passed. 1,651 tests");
    assert!(focused_inside(&rt, &words_key(PANE, &agent)));
}

#[test]
fn a_long_chat_quote_clamps_and_its_remove_button_stays_inside_at_both_widths() {
    let passage = "Unusuallylongunbrokentestingword "
        .repeat(32)
        .trim()
        .to_owned();
    for width in [760., 340.] {
        let (mut rt, agent) = chat_window((width, 700.));
        rt.update(|s, _| {
            s.chat_box_mut(crate::state::FIRST, &agent)
                .unwrap()
                .editor
                .draft
                .add(&passage);
            s.publish_chat_draft(crate::state::FIRST, &agent);
        });
        settle(&mut rt, 3);
        let field = rect_of(&rt, "prompt-2").unwrap();
        let button = rect_of(&rt, "chat-unquote-0").unwrap();
        let preview = rt
            .elements()
            .into_iter()
            .find(|e| e.text.as_deref() == Some(&passage))
            .unwrap();
        assert!(preview.text_cut, "the preview didn't clamp at {width}");
        assert!(preview.rect[0] + preview.rect[2] <= button[0] + 0.5);
        assert!(button[0] + button[2] <= field[0] + field[2]);
    }
}

#[test]
fn a_chat_at_rest_with_a_quote_requests_no_frame() {
    let (mut rt, agent) = chat_window((1100., 900.));
    quote(&mut rt);
    assert_eq!(draft(&rt, &agent).quotes.len(), 1);
    rt.frame(2.);
    settle(&mut rt, 12);
    assert_eq!(rt.wake_deadline(), None);
    assert!(!rt.frame(1. / 60.), "an idle quote requested a frame");
}

#[test]
fn a_quote_leaves_the_chat_in_place_and_the_comment_takes_mention_keys_first() {
    let (mut rt, agent) = chat_window((1100., 900.));
    rt.update(|s, tx| {
        let mut page = quote_page();
        let rows = page["messages"].as_array().unwrap().clone();
        let many = (0..20).flat_map(|index| {
            rows.iter().cloned().map(move |mut row| {
                let id = row["messageId"].as_str().unwrap();
                row["messageId"] = format!("{index}-{id}").into();
                row["ordinal"] = serde_json::Value::Null;
                row
            })
        });
        page["messages"] = many.collect();
        give_page(s, &agent, &page, Level::Conversation);
        s.draw_chat_lists();
        tx.scroll_to_y("chat-2", 150.);
    });
    settle(&mut rt, 4);
    // How far the chat is scrolled: how far Rune says its viewport's offset
    // carries the list of rows.
    let scrolled = |rt: &Runtime<App>| {
        rt.elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some("rows-2"))
            .expect("the chat's list is drawn")
            .scrolled[1]
    };
    let position = scrolled(&rt);
    let sight = rt
        .state
        .chat_reader(crate::state::FIRST, PANE, &agent)
        .unwrap()
        .in_sight();
    let list = rect_of(&rt, "chat-2").unwrap();
    quote(&mut rt);
    settle(&mut rt, 2);
    assert_eq!(rect_of(&rt, "chat-2").unwrap()[1], list[1]);
    assert!(rect_of(&rt, "chat-2").unwrap()[3] < list[3]);
    assert!((scrolled(&rt) - position).abs() <= 1.);
    assert_eq!(
        rt.state
            .chat_reader(crate::state::FIRST, PANE, &agent)
            .unwrap()
            .in_sight()
            .start,
        sight.start
    );
    press_text(&mut rt, "@");
    settle(&mut rt, 2);
    assert!(rect_of(&rt, "mention-list").is_some());
    press_key(&mut rt, Key::Down);
    assert!(focused_inside(&rt, &words_key(PANE, &agent)));
    press_key(&mut rt, Key::Escape);
    assert!(rect_of(&rt, "mention-list").is_none());
    assert!(focused_inside(&rt, &words_key(PANE, &agent)));
    press_key(&mut rt, Key::Escape);
    assert_eq!(keyboard_at(&rt), Some(pane_key(PANE)));
    assert_eq!(draft(&rt, &agent).quotes.len(), 1);
}
