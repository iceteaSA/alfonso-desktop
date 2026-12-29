//! Opening and closing windows as the person does. ⌘N / Ctrl+N and "Open
//! in a new window" open one window beside the window they are used in,
//! copying what it shows, also while an ask holds the keyboard and while
//! the key is held. ⌘W / Ctrl+W closes a window only on a fresh press
//! while another stays open. The main window hides when it closes beside
//! another and comes back for the next new window; the app quits when its
//! last window closes. Each window's system title follows its page.

use alfonso_core::panes::rail::{Choice, RailList, Sort};
use rune::{Env, Key, KeyEvent, Mods, Runtime, Shell, Tx};

use crate::placement::WindowFile;
use crate::shown::Shown;
use crate::state::window::MAIN;
use crate::state::{App, OPTIONS, Options};
use crate::views::NodeView as _;

/// The main window, as a handler running in a headless main window names
/// it.
const A: Option<&str> = None;

/// The field an ask's own words are typed in.
const OWN_WORDS: &str = "ask-own-words";

/// The platform's shortcut key with `letter`.
fn shortcut(letter: char) -> KeyEvent {
    KeyEvent {
        key: Key::Command(letter),
        mods: Mods {
            cmd: true,
            ..Mods::default()
        },
    }
}

/// One window on the design sample, started as the real start starts one,
/// with nothing saved and writing nothing, where the keys and rows that
/// open windows are offered.
fn started() -> Runtime<App> {
    started_in(None)
}

/// [`started`], saving the window file to `config` when one is given.
fn started_in(config: Option<&std::path::Path>) -> Runtime<App> {
    let _ = OPTIONS.set(Options {
        sample: true,
        ..Options::default()
    });
    crate::windows::let_tests_open_windows();
    let file = WindowFile::chosen(config, Vec::new());
    let app = crate::placement::start(crate::app(), file, &[], false);
    let mut rt = app.headless_runtime((1728., 1080.), Env::new(false, 1.));
    rt.set_wheel_glide(false);
    rt.frame(0.);
    rt
}

/// Runs `act` as a handler of the open shared window `key`.
fn in_window<R>(rt: &mut Runtime<App>, key: &str, act: impl FnOnce(&mut App, &mut Tx) -> R) -> R {
    rt.with_window(key, |window| {
        let mut out = None;
        window.update(|s, tx| out = Some(act(s, tx)));
        out.expect("the handler ran")
    })
    .unwrap_or_else(|| panic!("no window {key:?} is open"))
}

/// The keys of the open windows Rune shares the app's state with, besides
/// the main window.
fn shared(rt: &Runtime<App>) -> Vec<String> {
    rt.shared_window_keys()
        .into_iter()
        .map(str::to_owned)
        .collect()
}

/// The one shared window open.
fn only_shared(rt: &Runtime<App>) -> String {
    let keys = shared(rt);
    assert_eq!(keys.len(), 1, "one window beside the main window: {keys:?}");
    keys[0].clone()
}

/// Each registered window's number and the page it shows, in order.
fn shown(s: &App) -> Vec<(u64, String)> {
    s.windows
        .numbered()
        .map(|(number, window)| (number, window.pages.shown.clone()))
        .collect()
}

/// The Alfonso each group of the page a window shows follows there.
fn groups_shown(s: &App, key: Option<&str>) -> Vec<String> {
    s.view_of(key)
        .root
        .group_subjects()
        .into_iter()
        .map(|(_, agent)| agent.to_owned())
        .collect()
}

/// Gives the main window choices of its own: on Transcripts, another
/// Alfonso picked for the first group and a tab picked on the Focus page,
/// another Alfonso followed, a narrow rail and one workspace listed by
/// name ([`a_list`]).
fn choose_in_a(s: &mut App, tx: &mut Tx) -> String {
    let focus = &s.pages.get("Focus").unwrap().root;
    let pane = focus
        .panes()
        .into_iter()
        .find(|(pane, _)| !focus.tabs_of(*pane).is_empty())
        .unwrap()
        .0;
    assert!(s.next_pane_tab(A, pane), "a tab of A's own on Focus");
    s.open_view("Transcripts", tx);
    let (group, held) = s.page_of(A).root.groups()[0].clone();
    let other = s
        .model
        .agents
        .iter()
        .map(|agent| agent.id.clone())
        .find(|agent| *agent != held)
        .unwrap();
    assert!(s.pick_agent(A, group, &other));
    let a = s.windows.get_mut(A);
    *a.focus = other.clone();
    *a.rail_open = false;
    *a.rail_list = a_list();
    other
}

/// The rail list [`choose_in_a`] gives the main window: one workspace, in
/// name order.
fn a_list() -> RailList {
    RailList {
        sort: Sort::Name,
        choices: vec![Choice::Workspace("a-workspace".into())],
    }
}

#[test]
fn cmd_n_opens_one_window_copying_the_opener_while_an_ask_holds_the_keyboard_and_the_key_is_held() {
    let mut rt = started();
    rt.update(|s, tx| {
        choose_in_a(s, tx);
    });
    let mut id = String::new();
    rt.update(|s, _| {
        // The sample's ask with options, shown over the asks place.
        crate::ask_scene(s, crate::AskScene::Plain);
        id = s.model.asks.last().expect("the scene's ask").id.clone();
    });
    crate::screen_tests::settle(&mut rt, 4);
    rt.update(|_, tx| tx.focus(OWN_WORDS, false));
    crate::screen_tests::settle(&mut rt, 2);
    rt.key(KeyEvent {
        key: Key::Text("Draft words".into()),
        mods: Mods::default(),
    });
    crate::screen_tests::settle(&mut rt, 2);
    // The element holding the keyboard, and whether `words` show.
    let caret = |rt: &Runtime<App>, words: &str| {
        let elements = rt.elements();
        let focused = elements
            .iter()
            .find(|element| element.focused && !element.exiting)
            .and_then(|element| element.key.clone());
        let typed = elements.iter().any(|element| {
            !element.exiting
                && element
                    .text
                    .as_deref()
                    .is_some_and(|text| text.contains(words))
        });
        (focused, typed)
    };
    let typed = caret(&rt, "Draft words");
    assert!(
        typed.0.is_some() && typed.1,
        "the ask's field holds the keyboard and shows the words typed: {typed:?}"
    );

    // The chord with another modifier opens nothing.
    for mods in [
        Mods {
            shift: true,
            ..shortcut('n').mods
        },
        Mods {
            alt: true,
            ..shortcut('n').mods
        },
    ] {
        rt.key(KeyEvent {
            key: Key::Command('n'),
            mods,
        });
        rt.frame(1.);
    }
    assert!(shared(&rt).is_empty());

    rt.key(shortcut('n'));
    rt.frame(1.);
    for _ in 0..3 {
        rt.repeat_key(shortcut('n'));
        rt.frame(1.);
    }
    crate::screen_tests::settle(&mut rt, 2);

    let b = only_shared(&rt);
    let s = &rt.state;
    let (a_state, b_state) = (s.windows.get(A), s.windows.get(Some(b.as_str())));
    assert_eq!(b_state.pages.shown, a_state.pages.shown);
    assert!(!a_state.pages.choices.is_empty());
    assert_eq!(
        b_state.pages.choices, a_state.pages.choices,
        "B has A's picks and tabs on every page"
    );
    assert_eq!(*b_state.focus, *a_state.focus);
    assert!(!*b_state.rail_open);
    assert_eq!(*b_state.rail_list, a_list());
    assert!(b_state.dialog.is_none(), "B copies no dialog");
    assert_eq!(groups_shown(s, Some(&b)), groups_shown(s, A));
    assert!(
        matches!(&*a_state.dialog, Some(crate::dialog::Dialog::Ask(opened)) if opened.id == id),
        "A's ask stays open"
    );
    assert_eq!(
        caret(&rt, "Draft words"),
        typed,
        "A's field keeps its words and the keyboard"
    );
    assert_eq!(
        shown(&rt.state).iter().map(|(n, _)| *n).collect::<Vec<_>>(),
        [1, 2],
        "B is registered after A"
    );
    // A plain N typed in A's field still types, and opens nothing.
    rt.key(KeyEvent {
        key: Key::Text("n".into()),
        mods: Mods::default(),
    });
    crate::screen_tests::settle(&mut rt, 2);
    assert_eq!(caret(&rt, "Draft wordsn"), (typed.0, true));
    assert_eq!(shared(&rt), [b.as_str()]);
}

#[test]
fn cmd_n_opens_nothing_in_a_window_a_script_drives() {
    let mut rt = started();
    crate::windows::let_scripted_tests_open_windows();
    rt.key(shortcut('n'));
    rt.frame(1.);
    assert!(shared(&rt).is_empty());
}

#[test]
fn cmd_n_opens_nothing_while_windows_cannot_open() {
    let _ = OPTIONS.set(Options {
        sample: true,
        ..Options::default()
    });
    let file = WindowFile::chosen(None, Vec::new());
    let app = crate::placement::start(crate::app(), file, &[], false);
    let mut rt = app.headless_runtime((1440., 900.), Env::new(false, 1.));
    rt.frame(0.);
    rt.key(shortcut('n'));
    crate::screen_tests::settle(&mut rt, 2);
    assert_eq!(
        shared(&rt).is_empty(),
        !crate::windows::opens_windows(),
        "\u{2318}N opened a window while the person cannot open one"
    );
}

#[test]
fn open_in_a_new_window_shows_the_named_alfonso_first_on_the_focus_page_with_its_group_cursor() {
    let mut rt = started();
    let mut other = String::new();
    rt.update(|s, tx| other = choose_in_a(s, tx));
    let named = rt
        .state
        .model
        .agents
        .iter()
        .map(|agent| agent.id.clone())
        .find(|agent| *agent != other)
        .unwrap();
    rt.update(|s, tx| crate::windows::open_for(s, tx, &named));
    let b = only_shared(&rt);
    let s = &rt.state;
    let (a_state, b_state) = (s.windows.get(A), s.windows.get(Some(b.as_str())));
    assert_eq!(b_state.pages.shown, "Focus");
    assert_eq!(*b_state.focus, named);
    assert_eq!(groups_shown(s, Some(&b))[0], named);
    let first = s.pages.get("Focus").unwrap().root.groups()[0].0;
    assert_eq!(b_state.pages.last_group.get("Focus"), Some(&first));
    assert_eq!(
        b_state.pages.choices.get("Transcripts"),
        a_state.pages.choices.get("Transcripts"),
        "A's other picks come along"
    );
    assert_eq!(
        b_state
            .pages
            .choices
            .get("Focus")
            .map(|choices| &choices.tabs),
        a_state
            .pages
            .choices
            .get("Focus")
            .map(|choices| &choices.tabs),
        "and A's tabs"
    );
    assert_eq!(
        (*b_state.rail_open, &*b_state.rail_list),
        (false, &a_list())
    );
    // A shows what it showed.
    assert_eq!(a_state.pages.shown, "Transcripts");
    assert_eq!(*a_state.focus, other);
}

#[test]
fn open_in_a_new_window_with_no_focus_page_opens_the_openers_page_and_picks_nothing_without_a_group()
 {
    let mut rt = started();
    rt.update(|s, tx| {
        s.open_view("Focus", tx);
        crate::pages::act(s, alfonso_core::views::PageAction::Close, tx);
        s.open_view("Fleet", tx);
    });
    assert!(rt.state.pages.get("Focus").is_none());
    assert!(
        rt.state.page_of(A).root.groups().is_empty(),
        "Fleet has no group"
    );
    let named = rt.state.model.agents[0].id.clone();
    rt.update(|s, tx| crate::windows::open_for(s, tx, &named));
    let b = only_shared(&rt);
    let b_state = rt.state.windows.get(Some(b.as_str()));
    assert_eq!(b_state.pages.shown, "Fleet");
    assert_eq!(*b_state.focus, named);
    assert!(b_state.pages.choices.get("Fleet").is_none());
    assert!(b_state.pages.last_group.is_empty());
}

#[test]
fn the_rail_menu_offers_open_in_a_new_window_after_show() {
    use crate::screen_tests::menus::{labels, pick, secondary};
    use crate::screen_tests::rect_of;
    let open_menu = |rt: &mut Runtime<App>, id: &str| {
        let hit = rect_of(rt, &format!("rail-{id}")).expect("the Fonso is on the rail");
        secondary(rt, hit);
        labels(rt)
    };
    let mut rt = started();
    let agent = rt.state.model.agents[0].clone();
    let on = open_menu(&mut rt, &agent.id);
    let show = on
        .iter()
        .position(|label| *label == format!("Show {}", agent.name))
        .unwrap();
    assert_eq!(on[show + 1], "Open in a new window");
    pick(&mut rt, "Open in a new window");
    let b = only_shared(&rt);
    assert_eq!(*rt.state.windows.get(Some(b.as_str())).focus, agent.id);
}

#[test]
fn cmd_w_closes_a_window_only_on_a_fresh_press_while_another_stays_open() {
    let mut rt = started();
    // One window: nothing happens, and the app does not quit.
    rt.key(shortcut('w'));
    crate::screen_tests::settle(&mut rt, 1);
    assert_eq!(rt.shell_request, None);
    assert_eq!(rt.state.windows.iter().count(), 1);

    rt.update(crate::windows::new_window);
    rt.update(crate::windows::new_window);
    let [b, c] = <[String; 2]>::try_from(shared(&rt)).unwrap();
    // A fresh press in B closes B alone.
    rt.with_window(&b, |window| {
        window.frame(1.);
        window.key(shortcut('w'));
        window.frame(1.);
    });
    assert_eq!(shared(&rt), [c.as_str()]);
    assert!(!rt.state.windows.has(Some(b.as_str())));
    // Its repeats, now reaching A, close neither A nor C.
    for _ in 0..3 {
        rt.repeat_key(shortcut('w'));
        rt.frame(1.);
    }
    rt.with_window(&c, |window| {
        window.frame(1.);
        window.repeat_key(shortcut('w'));
        window.frame(1.);
    });
    assert_eq!(rt.shell_request, None);
    assert_eq!(shared(&rt), [c.as_str()]);
    assert_eq!(shown(&rt.state).len(), 2);
    // A fresh press in A closes A.
    rt.key(shortcut('w'));
    rt.frame(1.);
    assert_eq!(rt.shell_request, Some(Shell::Close));
}

#[test]
fn the_second_window_outlives_the_main_one_which_comes_back_for_the_next_window_and_the_last_close_quits()
 {
    let mut rt = started();
    rt.update(|s, tx| s.open_view("Transcripts", tx));
    rt.update(crate::windows::new_window);
    let b = only_shared(&rt);

    // The main window closes by itself: it is forgotten, and B goes on.
    rt.update(crate::placement::close_or_quit);
    assert_eq!(
        rt.shell_request, None,
        "closing the main window quit the app"
    );
    assert_eq!(shown(&rt.state), [(2, "Transcripts".to_owned())]);
    in_window(&mut rt, &b, |s, tx| s.open_view("Fleet", tx));
    rt.with_window(&b, |window| window.frame(1.));
    assert_eq!(rt.state.windows.get(Some(b.as_str())).pages.shown, "Fleet");

    // The hidden main window's hooks still run, under its own key, and
    // act on no window.
    let rail = *rt.state.windows.get(Some(b.as_str())).rail_open;
    rt.set_window_key(Some(MAIN));
    rt.update(|s, tx| {
        let hooks = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            crate::windows::on_key(s, &shortcut('\\'), tx);
            crate::windows::poll(s, 0., tx);
        }));
        assert!(
            hooks.is_ok(),
            "the hidden main window's keys or poll reached for a window"
        );
        // A wake from the app's own threads reaches the hidden main
        // window's poll, which passes it on to the open windows.
        Shown::peek(&s.window_place)
            .wake_flag()
            .store(true, std::sync::atomic::Ordering::Release);
        assert!(crate::windows::poll(s, 0., tx), "the wake goes on");
    });
    rt.frame(2.);
    rt.set_window_key(None);
    assert_eq!(*rt.state.windows.get(Some(b.as_str())).rail_open, rail);

    // A new window from B shows the main window again instead.
    in_window(&mut rt, &b, crate::windows::new_window);
    assert_eq!(shared(&rt), [b.as_str()], "no window was added beside it");
    assert_eq!(
        shown(&rt.state),
        [(2, "Fleet".to_owned()), (3, "Fleet".to_owned())],
        "the main window is registered after B, on B's page"
    );
    assert!(rt.state.windows.has(A));

    // B closes: the main window is the last, and its close quits.
    assert!(rt.request_close_window(&b));
    assert_eq!(rt.shell_request, None);
    assert_eq!(shown(&rt.state), [(3, "Fleet".to_owned())]);
    rt.update(crate::placement::close_or_quit);
    assert_eq!(rt.shell_request, Some(Shell::Quit));
}

#[test]
fn closing_the_last_window_beside_a_hidden_main_window_quits() {
    let mut rt = started();
    rt.update(crate::windows::new_window);
    let b = only_shared(&rt);
    rt.update(crate::placement::close_or_quit);
    assert_eq!(rt.shell_request, None);
    assert!(rt.request_close_window(&b));
    assert_eq!(rt.shell_request, Some(Shell::Quit));
    assert_eq!(
        shown(&rt.state),
        [(2, "Focus".to_owned())],
        "the last window keeps its state and record"
    );
}

const KEEP_OPEN: &str = "close-keep-open";
const CLOSE_ANYWAY: &str = "close-anyway";
const DISMISS_CLOSE: &str = "close-question-dismiss";

#[test]
fn close_question_names_files_settings_recording_and_the_form_it_covers() {
    use crate::screen_tests::{click, rect_of, settle, top_of};
    use alfonso_core::app_update::Unfinished;

    let mut rt = started();
    let agent = crate::rail::order(&rt.state.model, None)[0].id.clone();
    rt.update(|s, _| {
        crate::panes::settings::scene(s, crate::panes::settings::Scene::Changed);
        crate::dialog::restart::scenes::record(s);
        let file = alfonso_core::attachments::stage("notes.txt", b"notes".to_vec()).unwrap();
        s.composer_mut(&agent)
            .unwrap()
            .files_mut()
            .staged
            .push(file);
        crate::dialog::new_room::open(s, A);
    });
    settle(&mut rt, 3);
    rt.update(|_, tx| tx.focus("room-title", false));
    rt.key(KeyEvent::from(Key::Text("An unsaved room".into())));
    settle(&mut rt, 2);
    assert!(top_of(&rt, "An unsaved room").is_some());
    let unfinished = [
        Unfinished::Recording,
        Unfinished::Settings,
        Unfinished::Files,
        Unfinished::Form,
    ];
    assert_eq!(crate::unfinished::list(&rt.state), unfinished);

    for answer in [None, Some(Key::Enter), Some(Key::Escape)] {
        assert_eq!(rt.request_close(), rune::CloseResponse::Defer);
        settle(&mut rt, 3);
        assert!(rt.shell_request.is_none());
        assert!(top_of(&rt, "Close Alfonso?").is_some());
        for one in unfinished {
            assert!(top_of(&rt, one.words()).is_some(), "{one:?}");
        }
        let tree = rt.accessibility_tree();
        for (key, label) in [(KEEP_OPEN, "Keep open"), (CLOSE_ANYWAY, "Close anyway")] {
            let (_, node) = tree
                .nodes
                .iter()
                .find(|(_, node)| node.author_id() == Some(key))
                .unwrap();
            assert_eq!(node.role(), rune::accesskit::Role::Button);
            assert_eq!(node.label(), Some(label));
        }
        if let Some(key) = answer {
            assert!(
                rt.elements().iter().any(|el| {
                    el.focused && !el.exiting && el.key.as_deref() == Some(KEEP_OPEN)
                })
            );
            rt.key(KeyEvent::from(key));
        } else {
            let close = rect_of(&rt, DISMISS_CLOSE).unwrap();
            click(&mut rt, close);
        }
        settle(&mut rt, 3);
        assert!(rt.shell_request.is_none());
        assert!(rect_of(&rt, KEEP_OPEN).is_none());
        assert!(matches!(
            &*rt.state.windows.first().dialog,
            Some(crate::dialog::Dialog::NewRoom(_))
        ));
        assert!(top_of(&rt, "An unsaved room").is_some());
        assert_eq!(crate::unfinished::list(&rt.state), unfinished);
    }
}

#[test]
fn close_question_tracks_work_and_goes_away_without_closing() {
    use crate::screen_tests::{rect_of, settle, top_of};
    use alfonso_core::app_update::Unfinished;

    let mut rt = started();
    let agent = crate::rail::order(&rt.state.model, None)[0].id.clone();
    rt.update(|s, _| crate::dialog::restart::scenes::record(s));
    assert_eq!(rt.request_close(), rune::CloseResponse::Defer);
    settle(&mut rt, 3);
    assert!(top_of(&rt, Unfinished::Recording.words()).is_some());
    rt.update(|s, _| {
        s.voice.forget_for_test(&crate::voice::VoiceBox::Chat {
            agent: agent.clone(),
        });
        let file = alfonso_core::attachments::stage("notes.txt", b"notes".to_vec()).unwrap();
        s.composer_mut(&agent)
            .unwrap()
            .files_mut()
            .staged
            .push(file);
    });
    settle(&mut rt, 3);
    assert!(top_of(&rt, Unfinished::Recording.words()).is_none());
    assert!(top_of(&rt, Unfinished::Files.words()).is_some());
    rt.update(|s, _| s.composer_mut(&agent).unwrap().files_mut().staged.clear());
    settle(&mut rt, 3);
    assert!(rect_of(&rt, CLOSE_ANYWAY).is_none());
    assert!(rt.shell_request.is_none());
    assert_eq!(rt.request_close(), rune::CloseResponse::Close);
    assert!(rt.window_closed());
}

#[test]
fn close_question_asks_only_for_the_last_window_and_defers_early_repeats() {
    let mut rt = started();
    rt.update(crate::windows::new_window);
    let b = only_shared(&rt);
    rt.update(|s, _| crate::dialog::restart::scenes::record(s));
    assert_eq!(rt.request_close(), rune::CloseResponse::Close);
    let opened_at = rt.state.gate_clock;
    assert!(!rt.request_close_window(&b));
    assert!(
        !rt.request_close_window(&b),
        "an immediate repeat must wait"
    );
    rt.with_window(&b, |window| {
        crate::screen_tests::settle(window, 3);
        assert!(crate::screen_tests::rect_of(window, CLOSE_ANYWAY).is_some());
    })
    .unwrap();
    rt.update(|s, _| s.gate_clock = opened_at + 0.75);
    assert!(!rt.request_close_window(&b), "less than a second must wait");
    rt.update(|s, _| s.gate_clock = opened_at + 1.);
    assert!(rt.request_close_window(&b));
    assert_eq!(rt.shell_request, Some(Shell::Quit));
}

#[test]
fn close_question_user_quit_defers_early_repeats() {
    use rune::{QuitReason, QuitResponse};

    let mut rt = started();
    rt.update(|s, _| crate::dialog::restart::scenes::record(s));
    assert_eq!(rt.request_quit(QuitReason::User), QuitResponse::Defer);
    assert_eq!(rt.request_quit(QuitReason::User), QuitResponse::Defer);
    assert!(!rt.quitted());
    rt.update(|s, _| s.gate_clock += 0.75);
    assert_eq!(rt.request_quit(QuitReason::User), QuitResponse::Defer);
    rt.update(|s, _| s.gate_clock += 0.25);
    assert_eq!(rt.request_quit(QuitReason::User), QuitResponse::Quit);
    assert!(rt.quitted());
}

#[test]
fn close_question_brings_the_window_forward() {
    let mut rt = started();
    rt.update(|s, _| crate::dialog::restart::scenes::record(s));
    rt.window_focus(false);
    assert!(!rt.window_focused());
    assert_eq!(rt.request_close(), rune::CloseResponse::Defer);
    assert!(
        rt.window_focused(),
        "show the window that asks the question"
    );
}

#[test]
fn close_question_blocks_the_new_window_shortcut() {
    let mut rt = started();
    rt.update(|s, _| crate::dialog::restart::scenes::record(s));
    assert_eq!(rt.request_close(), rune::CloseResponse::Defer);
    crate::screen_tests::settle(&mut rt, 3);
    rt.key(shortcut('n'));
    rt.frame(0.);
    assert!(shared(&rt).is_empty(), "nothing opens under the question");
    assert!(crate::screen_tests::rect_of(&rt, KEEP_OPEN).is_some());
}

#[test]
fn close_question_never_blocks_session_end_or_an_unspecified_quit() {
    use rune::{QuitReason, QuitResponse};

    for (reason, asking) in [
        (QuitReason::SessionEnd, false),
        (QuitReason::SessionEnd, true),
        (QuitReason::Unknown, false),
        (QuitReason::Unknown, true),
    ] {
        let mut rt = started();
        rt.update(|s, _| crate::dialog::restart::scenes::record(s));
        if asking {
            assert_eq!(rt.request_close(), rune::CloseResponse::Defer);
        }
        assert_eq!(rt.request_quit(reason), QuitResponse::Quit);
        assert!(rt.quitted());
    }
}

#[test]
fn close_question_names_work_in_progress_and_allows_a_user_quit() {
    use crate::dialog::update::scenes::{RESTARTING, RUN, run};
    use crate::screen_tests::{click, rect_of, settle, top_of};
    use alfonso_core::app_update::Unfinished;
    use rune::{QuitReason, QuitResponse};

    for work in [Unfinished::SetupRuns, Unfinished::Update] {
        let mut rt = started();
        rt.update(|s, _| match work {
            Unfinished::SetupRuns => crate::dialog::setup::scenes::window(s, "setup-progress"),
            Unfinished::Update => run(s, RUN, RESTARTING, None, &[]),
            _ => unreachable!(),
        });
        assert_eq!(rt.request_quit(QuitReason::User), QuitResponse::Defer);
        settle(&mut rt, 3);
        assert!(top_of(&rt, work.words()).is_some());
        let close = rect_of(&rt, CLOSE_ANYWAY).unwrap();
        click(&mut rt, close);
        assert_eq!(rt.shell_request, Some(Shell::Quit));
    }
}

#[test]
fn close_question_keyboard_confirmation_saves_the_last_windows_place_and_drafts() {
    use crate::screen_tests::settle;

    let folder = Folder::new("close-question");
    let mut rt = started_in(Some(&folder.0));
    rt.update(crate::windows::new_window);
    let b = only_shared(&rt);
    assert_eq!(rt.request_close(), rune::CloseResponse::Close);
    rt.update(|s, _| crate::dialog::restart::scenes::record(s));
    assert!(!rt.request_close_window(&b));

    let draft = folder.0.join(alfonso_core::drafts::FILE);
    let rail_open = folder.records()[0].rail_open.unwrap();
    rt.with_window(&b, |window| {
        settle(window, 3);
        let focused = |window: &Runtime<App>| {
            window
                .elements()
                .iter()
                .any(|el| el.focused && !el.exiting && el.key.as_deref() == Some(CLOSE_ANYWAY))
        };
        for _ in 0..6 {
            if focused(window) {
                break;
            }
            window.key(KeyEvent::from(Key::Tab));
            settle(window, 1);
        }
        assert!(focused(window), "Tab reaches Close anyway");
        window.update(|s, tx| {
            *s.windows.get_mut(tx.window_key()).rail_open = !rail_open;
            *s.drafts = crate::drafts::DraftsFile::open(Some(&folder.0));
            s.drafts.set_text("chat", "Draft at close".into());
        });
        assert_eq!(folder.records()[0].rail_open, Some(rail_open));
        assert!(!draft.exists());
        window.key(KeyEvent::from(Key::Enter));
        window.frame(0.);
    })
    .unwrap();
    assert_eq!(rt.shell_request, Some(Shell::Quit));
    assert_eq!(folder.records()[0].rail_open, Some(!rail_open));
    assert!(
        std::fs::read_to_string(draft)
            .unwrap()
            .contains("Draft at close")
    );
}

#[test]
fn each_windows_system_title_follows_its_page_also_when_another_window_renames_or_closes_it() {
    let title = |rt: &Runtime<App>, number: u64| {
        Shown::peek(&rt.state.window_place)
            .title(number)
            .map(str::to_owned)
    };
    let mut rt = started();
    assert_eq!(title(&rt, 1).as_deref(), Some("Alfonso \u{2014} Focus"));
    rt.update(crate::windows::new_window);
    let b = only_shared(&rt);
    in_window(&mut rt, &b, |s, tx| s.open_view("Transcripts", tx));
    rt.with_window(&b, |window| window.frame(1.));
    rt.frame(1.);
    assert_eq!(title(&rt, 1).as_deref(), Some("Alfonso \u{2014} Focus"));
    // The Transcripts page goes by the title its tab shows.
    let transcripts = rt
        .state
        .pages
        .get("Transcripts")
        .unwrap()
        .title()
        .to_owned();
    assert_eq!(
        title(&rt, 2),
        Some(format!("Alfonso \u{2014} {transcripts}"))
    );

    // B renames A's page, then closes it: A's title follows each time.
    in_window(&mut rt, &b, |s, tx| {
        s.edit_page(tx.window_key(), "Focus", false, |page| {
            page.set_title("Watch".into());
            Some(())
        });
    });
    rt.frame(2.);
    assert_eq!(title(&rt, 1).as_deref(), Some("Alfonso \u{2014} Watch"));
    in_window(&mut rt, &b, |s, tx| {
        s.open_view("Focus", tx);
        crate::pages::act(s, alfonso_core::views::PageAction::Close, tx);
    });
    rt.frame(3.);
    let moved_to = rt.state.view_of(A).title().to_owned();
    assert_ne!(moved_to, "Watch");
    assert_eq!(title(&rt, 1), Some(format!("Alfonso \u{2014} {moved_to}")));
}

/// A settings folder for one test, removed after it.
struct Folder(std::path::PathBuf);

impl Folder {
    fn new(test: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("alfonso-open-close-{test}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    /// The page of each record the window file holds, in order.
    fn saved_pages(&self) -> Vec<String> {
        self.records()
            .into_iter()
            .map(|record| record.page)
            .collect()
    }

    /// Every record the window file holds, in order.
    fn records(&self) -> Vec<alfonso_core::placement::WindowRecord> {
        alfonso_core::placement::WindowRecords::read(Some(&self.0), |line| panic!("{line}")).windows
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_new_window_is_saved_at_once_and_closing_it_beside_another_forgets_its_record() {
    let folder = Folder::new("forget");
    let mut rt = started_in(Some(&folder.0));
    rt.update(|s, tx| s.open_view("Transcripts", tx));
    rt.frame(1.);
    rt.update(|s, _| s.window_place.finish_writes());
    assert_eq!(folder.saved_pages(), ["Transcripts"]);
    rt.update(crate::windows::new_window);
    assert_eq!(
        folder.saved_pages(),
        ["Transcripts", "Transcripts"],
        "a kill straight after opening still reopens both"
    );
    let b = only_shared(&rt);
    in_window(&mut rt, &b, |s, tx| s.open_view("Fleet", tx));
    rt.with_window(&b, |window| window.frame(1.));
    rt.update(|s, _| s.window_place.finish_writes());
    assert_eq!(folder.saved_pages(), ["Transcripts", "Fleet"]);
    assert!(rt.request_close_window(&b));
    assert_eq!(folder.saved_pages(), ["Transcripts"]);
    assert_eq!(rt.shell_request, None);
    assert_eq!(shown(&rt.state), [(1, "Transcripts".to_owned())]);
}

/// A new window opens with the rail list its opener applied, then keeps its
/// own: a change in either leaves the other's as it was, and each window's
/// record saves its own list under `rail_list`, never under the `scope`
/// earlier builds wrote.
#[test]
fn a_new_window_takes_its_openers_rail_list_then_each_keeps_its_own() {
    let folder = Folder::new("rail-list");
    let mut rt = started_in(Some(&folder.0));
    rt.update(|s, tx| {
        choose_in_a(s, tx);
    });
    rt.update(crate::windows::new_window);
    let b = only_shared(&rt);
    assert_eq!(
        *rt.state.windows.get(Some(b.as_str())).rail_list,
        a_list(),
        "the new window starts with its opener's list"
    );
    let every = RailList::default();
    in_window(&mut rt, &b, |s, tx| {
        *s.windows.get_mut(tx.window_key()).rail_list = RailList::default();
    });
    rt.update(|s, _| s.windows.get_mut(A).rail_list.sort = Sort::Project);
    rt.frame(1.);
    rt.with_window(&b, |window| window.frame(1.));
    let by_project = RailList {
        sort: Sort::Project,
        ..a_list()
    };
    assert_eq!(*rt.state.windows.get(A).rail_list, by_project);
    assert_eq!(*rt.state.windows.get(Some(b.as_str())).rail_list, every);
    rt.update(|s, _| s.window_place.finish_writes());
    let saved: Vec<_> = folder
        .records()
        .into_iter()
        .map(|record| record.rail_list)
        .collect();
    assert_eq!(saved, [Some(by_project), Some(every)]);
    let text = std::fs::read_to_string(folder.0.join(alfonso_core::placement::FILE_NAME)).unwrap();
    assert!(
        !text.contains("\"scope\""),
        "no record writes scope: {text}"
    );
    assert_eq!(text.matches("\"rail_list\"").count(), 2, "{text}");
}
