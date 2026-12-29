//! A Fonso moves to Birch, a computer that Willow, this one, is paired with
//! and that Alfonso here can't read chats from: it isn't connected to Birch,
//! or Birch is off. What the chat had stays, a notice stands in place of its
//! message box, nothing goes out, and all of it is back with the link.

use alfonso_core::wire::computers::{Candidate, Candidates, Device, DeviceEvent, Inventory};
use rune::{Key, KeyEvent, Mods, Runtime};

use super::paired_reads::{Paired, computer, drawn, window};
use super::{click, keyboard_at, physical_return, rect_of, settle, top_of, window_of};
use crate::chat::composer::words_key;
use crate::chat::moved_away::{button_key, notice_key};
use crate::source::moved_away::BIRCH;
use crate::state::{App, FIRST};
use crate::views::Component;

const DRAFT: &str = "When does the wheat go in?";

fn chat_pane(rt: &Runtime<App>) -> u64 {
    let root = &rt.state.view_of(FIRST).root;
    let mut panes = root.panes().into_iter();
    let chat = panes.find(|(_, component)| *component == Component::Chat);
    chat.expect("a chat").0
}

/// Birch as Connected Devices' watch and the account's list have it.
fn list_birch(s: &mut App, tunnel: &str) {
    s.data
        .apply_computer_devices(DeviceEvent::Snapshot(Inventory {
            name: Some("Willow".into()),
            devices: vec![Device {
                fingerprint: BIRCH[1].into(),
                name: Some(BIRCH[2].into()),
                class: "computer".into(),
                trust: Some("verified".into()),
                tunnel: tunnel.into(),
                ..Device::default()
            }],
            ..Inventory::default()
        }));
    let birch = Candidate {
        fingerprint: BIRCH[1].into(),
        name: BIRCH[2].into(),
        platform: "linux".into(),
        state: "paired".into(),
        online: None,
        last_seen_ms: None,
    };
    s.data.computers.apply_read(Ok((
        Candidates {
            registry: "synced".into(),
            automatic_shares: None,
            devices: vec![birch],
        },
        Vec::new(),
    )));
}

/// A window whose Fonso has a chat here, with words typed and the keyboard in
/// the box.
fn typing() -> (Paired, u64) {
    let mut w = window();
    let agent = w.agent.clone();
    let id = agent.clone();
    w.rt.update(move |s, _| s.chat_draft(FIRST, &id).insert(DRAFT));
    settle(&mut w.rt, 2);
    let pane = chat_pane(&w.rt);
    let words = words_key(pane, &agent);
    assert!(rect_of(&w.rt, "send").is_some(), "the box is there");
    let field = words.clone();
    w.rt.update(move |_, tx| tx.focus(field, false));
    settle(&mut w.rt, 2);
    assert_eq!(*w.rt.state.windows.first().chat_typing, Some(pane));
    (w, pane)
}

/// The Fonso lives on Birch now, and Agents and Projects has no name for it.
fn moves(w: &mut Paired) {
    let agent = w.agent.clone();
    w.rt.update(move |s, _| {
        s.data.scene_birch(Some(BIRCH[2]));
        s.data.scene_on_birch(&agent);
    });
}

fn title(w: &Paired) -> String {
    let name = &w.rt.state.agent(&w.agent).unwrap().name;
    format!("{name} lives on Birch now.")
}

fn draft(w: &Paired) -> String {
    w.rt.state.composer(&w.agent).unwrap().draft.message()
}

#[test]
fn letters_after_click_do_nothing_if_the_chat_has_no_message_box() {
    let (mut w, pane) = typing();
    moves(&mut w);
    w.until("the chat has only its notice", |rt| {
        rect_of(rt, &notice_key(pane)).is_some()
    });
    let before = w.rt.state.view_of(FIRST).root.clone();
    let [x, y, _, _] = rect_of(&w.rt, &crate::holder::pane_key(pane)).unwrap();
    click(&mut w.rt, [x + 12., y + 16., 0., 0.]);
    assert_eq!(keyboard_at(&w.rt), Some(crate::holder::pane_key(pane)));
    super::type_without_a_frame(&mut w.rt, "we expect a limit here");
    assert_eq!(w.rt.state.view_of(FIRST).root, before);
    assert!(!w.rt.state.windows.first().layout.on);
    assert!(w.rt.state.windows.first().dialog.is_none());
    assert_eq!(draft(&w), DRAFT);
}

#[test]
fn a_notice_as_high_as_the_box_takes_its_place_and_nothing_is_sent() {
    let (mut w, pane) = typing();
    let agent = w.agent.clone();
    let chat = w.rt.state.data.chat_of(&agent);
    assert!(chat.is_some());
    let boxed = rect_of(&w.rt, &crate::chat::pane::prompt_key(pane)).expect("the box");
    // A notice drawn before any box is as high as a box of one line.
    assert!(
        (boxed[3] - crate::chat::moved_away::BOX_LEAST).abs() < 0.6,
        "{boxed:?}"
    );
    moves(&mut w);
    w.until("the notice", |rt| rect_of(rt, &notice_key(pane)).is_some());
    settle(&mut w.rt, 2);
    assert!(drawn(&w.rt, &title(&w)));
    assert!(drawn(
        &w.rt,
        "Connect Alfonso to Birch to go on with this chat here."
    ));
    // At the box's very place, so nothing over it moves.
    assert_eq!(rect_of(&w.rt, &notice_key(pane)), Some(boxed));
    assert!(rect_of(&w.rt, "send").is_none(), "no box is left");
    assert!(rect_of(&w.rt, "attach").is_none());

    // The keyboard went to the button, and no key writes or sends.
    assert_eq!(keyboard_at(&w.rt), Some(button_key(pane)));
    let key = |w: &mut Paired, key: Key, mods: Mods| {
        w.rt.key(KeyEvent { key, mods });
        w.rt.frame(0.);
    };
    let shortcut = Mods {
        cmd: true,
        ..Mods::default()
    };
    let shifted = Mods {
        shift: true,
        ..shortcut
    };
    let to_pane = crate::holder::pane_key(pane);
    for at in [button_key(pane), to_pane.clone()] {
        let focus = at.clone();
        w.rt.update(move |_, tx| tx.focus(focus, false));
        settle(&mut w.rt, 1);
        key(&mut w, Key::Text("/".into()), Mods::default());
        key(&mut w, Key::Text("q".into()), Mods::default());
        key(&mut w, Key::Command('m'), shifted);
        key(&mut w, Key::Command('a'), shifted);
        key(&mut w, Key::Enter, shortcut);
        key(&mut w, Key::Enter, shifted);
    }
    // Return in the chat, which goes to the box where there is one.
    w.rt.update(move |_, tx| tx.focus(to_pane, false));
    settle(&mut w.rt, 1);
    key(&mut w, Key::Enter, Mods::default());
    settle(&mut w.rt, 1);
    assert_eq!(keyboard_at(&w.rt), Some(button_key(pane)));

    // Nor does a send that was pressed before the box went.
    let (id, sent) = (agent.clone(), std::rc::Rc::new(std::cell::Cell::new(true)));
    let went = sent.clone();
    w.rt.update(move |s, tx| {
        *s.windows.first_mut().gate = alfonso_core::gate::Gate::settled(crate::gate::now(s));
        went.set(s.chat_send(&id, false, "send", &format!("chat-{pane}"), false, tx));
    });
    assert!(!sent.get());
    assert_eq!(w.rt.state.chat_withholds(&agent, &[]), Some(title(&w)));
    assert!(w.rt.state.data.outbox.for_agent(&agent).next().is_none());
    assert!(!w.here.asked().iter().any(|asked| asked.write));
    assert_eq!(draft(&w), DRAFT);

    // Its session is named by no list any more, and the chat stays its own.
    w.rt.update(|s, _| {
        let id = s.windows.first().focus.clone();
        s.data.residences.rows.get_mut(&*id).unwrap().residence = None;
    });
    settle(&mut w.rt, 1);
    assert_eq!(w.rt.state.data.chat_of(&agent), chat);
}

#[test]
fn the_box_and_its_words_come_back_with_the_link() {
    let (mut w, pane) = typing();
    let agent = w.agent.clone();
    moves(&mut w);
    w.until("the notice", |rt| rect_of(rt, &notice_key(pane)).is_some());
    assert!(rect_of(&w.rt, "send").is_none());
    // The app is connected to Birch, first with no answer from it yet.
    let there = computer(&[&agent]);
    for link in [None, Some(there.link())] {
        let ready = link.is_some();
        w.rt.update(move |s, _| {
            let link = (BIRCH[1].to_owned(), link);
            s.data.links.stand_in(&[(BIRCH[1], BIRCH[0])], [link]);
        });
        settle(&mut w.rt, 2);
        if !ready {
            // A moment without one says nothing, and then where it hangs.
            for _ in 0..3 {
                w.rt.frame(1.);
            }
            w.until("that Birch is off", |rt| {
                drawn(rt, "Birch isn\u{2019}t connected right now.")
            });
            assert!(drawn(&w.rt, &title(&w)));
            assert!(rect_of(&w.rt, &button_key(pane)).is_none());
            assert_eq!(keyboard_at(&w.rt), Some(crate::holder::pane_key(pane)));
        }
    }
    w.until("the box", |rt| rect_of(rt, "send").is_some());
    assert!(rect_of(&w.rt, &notice_key(pane)).is_none());
    assert_eq!(draft(&w), DRAFT);
    assert!(drawn(&w.rt, DRAFT));
}

#[test]
fn open_computers_opens_the_page_at_that_computers_row() {
    for by_key in [false, true] {
        let (mut w, pane) = typing();
        moves(&mut w);
        w.rt.update(|s, _| list_birch(s, "established"));
        let button = button_key(pane);
        w.until("the button", |rt| rect_of(rt, &button).is_some());
        settle(&mut w.rt, 2);
        if by_key {
            assert_eq!(keyboard_at(&w.rt), Some(button));
            physical_return(&mut w.rt);
        } else {
            let at = rect_of(&w.rt, &button).unwrap();
            click(&mut w.rt, at);
        }
        settle(&mut w.rt, 4);
        assert_eq!(w.rt.state.view_of(FIRST).title(), "Computers");
        let open = w.rt.elements().into_iter().find(|e| {
            e.expanded == Some(true)
                && !e.exiting
                && e.label
                    .as_deref()
                    .is_some_and(|label| label.starts_with("Birch"))
        });
        assert!(open.is_some(), "Birch's row is open");
        assert!(!w.here.asked().iter().any(|asked| asked.write));
    }
}

/// A computer that neither module names, and one whose name comes later.
#[test]
fn a_computer_without_a_name_reads_as_a_sentence_until_its_name_comes() {
    let (mut w, pane) = typing();
    let agent = w.agent.clone();
    w.rt.update(move |s, _| {
        s.data.scene_on_birch(&agent);
    });
    w.until("the notice", |rt| rect_of(rt, &notice_key(pane)).is_some());
    assert!(drawn(&w.rt, " lives on another computer now."));
    assert!(drawn(
        &w.rt,
        "Connect Alfonso to that computer to go on with this chat here."
    ));
    w.rt.update(|s, _| s.data.scene_birch(Some(BIRCH[2])));
    settle(&mut w.rt, 2);
    assert!(drawn(&w.rt, &title(&w)));
    assert!(!drawn(&w.rt, "another computer"));
}

/// What people get until the notice is on.
#[test]
fn nothing_of_it_shows_while_it_is_switched_off() {
    alfonso_core::panes::moved_away::off_in_this_test();
    let (mut w, pane) = typing();
    moves(&mut w);
    w.idle();
    assert!(rect_of(&w.rt, &notice_key(pane)).is_none());
    assert!(rect_of(&w.rt, "send").is_some());
    assert!(!drawn(&w.rt, "On Birch"));
}

/// The rail's line of a Fonso, on Fleet too, whose cards name no computer:
/// Connected Devices' name where Agents and Projects gives none, once it
/// comes, and after a rename.
#[test]
fn the_rail_names_a_moved_fonsos_computer_and_follows_a_rename() {
    let mut w = window();
    let agent = w.agent.clone();
    w.rt.update(move |s, _| {
        s.data.scene_on_birch(&agent);
    });
    w.idle();
    let lines = |rt: &Runtime<App>, words: &str| {
        let elements = rt.elements().into_iter();
        elements
            .filter(|e| !e.exiting && e.text.as_deref() == Some(words))
            .count()
    };
    assert_eq!(lines(&w.rt, "Another computer"), 1, "the rail's line");
    for name in [BIRCH[2], "Alder"] {
        w.rt.update(move |s, _| s.data.scene_birch(Some(name)));
        settle(&mut w.rt, 2);
        assert_eq!(lines(&w.rt, name), 1, "the rail says {name}");
    }
    w.rt.update(|s, tx| s.open_view("Fleet", tx));
    settle(&mut w.rt, 3);
    assert_eq!(lines(&w.rt, "Alder"), 1, "the rail beside Fleet");
    assert_eq!(lines(&w.rt, "Another computer"), 0);
}

/// Panes with nothing of the session say where the Fonso is, and none that it
/// has no session, or that it reads for good.
#[test]
fn the_panes_about_its_session_say_where_it_is() {
    let show = crate::scene_table::picture_scenes()
        .iter()
        .find(|(name, _)| *name == "focus-moved-away")
        .unwrap()
        .1;
    let mut rt = window_of((1440., 900.));
    rt.update(|s, _| show(s));
    settle(&mut rt, 4);
    let root = &rt.state.view_of(FIRST).root;
    let about: Vec<_> = root
        .panes()
        .into_iter()
        .map(|(_, component)| component)
        .filter(|component| {
            use Component as C;
            matches!(
                component,
                C::Board
                    | C::Asks
                    | C::Work
                    | C::Timeline
                    | C::Cache
                    | C::Context
                    | C::Breakdown
                    | C::Notes
            )
        })
        .collect();
    assert!(about.len() >= 6, "{about:?}");
    let said = rt.elements().into_iter();
    let said = said
        .filter(|e| !e.exiting && e.text.as_deref() == Some("On Birch"))
        .count();
    assert_eq!(said, about.len(), "{about:?}");
    for words in [
        "This Fonso has no session to read.",
        "Reading\u{2026}",
        "Reading the board\u{2026}",
        "No lanes yet",
    ] {
        assert!(top_of(&rt, words).is_none(), "{words}");
    }
}
