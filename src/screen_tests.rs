//! Tests of the whole window with no screen. Rune builds the view, lays it
//! out and takes input as it does in a window, and a test reads back where
//! things are. They guard what a picture of one moment can't show: that
//! nothing moves when it shouldn't.

use crate::views::NodeView as _;

use alfonso_core::gate::Gate;
use rune::{Env, Key, KeyEvent, Mods, Runtime};

use crate::chat::levels::Level;
use crate::chat::sample;
use crate::holder::pane_key;
use crate::state::{self, App, Options, now_ms};

/// A helper can take a whole runtime by value and return it through several
/// more helpers. The Calendar test exhausted the Windows test stack this
/// way. Budget at most 1/32 of a 2 MiB stack per copy.
#[test]
fn a_window_keeps_bulk_state_off_the_stack() {
    let bytes = std::mem::size_of::<Runtime<App>>();
    assert!(bytes <= 64 * 1024, "one window holds {bytes} bytes inline");
}

mod accent;
#[cfg(tests_in = "screens")]
mod app_icon;
#[cfg(tests_in = "screens_chat")]
mod arrival_cards;
pub(crate) mod arrivals;
#[cfg(tests_in = "screens")]
mod brain_windows;
mod busy_fleet;
pub(crate) mod buttons;
#[cfg(tests_in = "screens_chat")]
mod call_dialog_chat;
#[cfg(tests_in = "screens_chat")]
mod chat_call_words;
#[cfg(tests_in = "screens_chat")]
mod chat_detail;
mod chat_files;
#[cfg(tests_in = "screens_chat")]
mod chat_fill;
#[cfg(tests_in = "screens_chat")]
mod chat_hand_off;
mod chat_keys;
#[cfg(tests_in = "screens_chat")]
mod chat_left;
mod chat_marks;
#[cfg(tests_in = "screens_chat")]
mod chat_narrow_rows;
#[cfg(tests_in = "screens_chat")]
mod chat_not_readable;
#[cfg(tests_in = "screens_chat")]
mod chat_notices;
mod chat_quotes;
#[cfg(tests_in = "screens_chat")]
mod chat_replay;
#[cfg(tests_in = "screens_chat")]
mod chat_result_cut;
#[cfg(tests_in = "screens_chat")]
mod chat_result_cut_hosts;
#[cfg(tests_in = "screens_chat")]
mod chat_retention;
pub(crate) mod chat_retry;
#[cfg(tests_in = "screens_chat")]
mod chat_ring;
#[cfg(tests_in = "screens_chat")]
mod chat_running;
#[cfg(tests_in = "screens_chat")]
mod chat_say;
#[cfg(tests_in = "screens_chat")]
mod chat_say_video;
mod chat_shortcuts;
#[cfg(tests_in = "screens_chat")]
mod chat_speed;
#[cfg(tests_in = "screens_chat")]
mod chat_start;
#[cfg(tests_in = "screens_chat")]
mod chat_steps;
#[cfg(tests_in = "screens_chat")]
mod chat_still;
#[cfg(tests_in = "screens_chat")]
mod chat_tabs;
#[cfg(tests_in = "screens_chat")]
mod chat_unlocking;
#[cfg(tests_in = "screens_chat")]
mod chat_video;
#[cfg(tests_in = "screens_windows")]
mod clock;
#[cfg(tests_in = "screens")]
mod computer_names;
#[cfg(tests_in = "screens")]
mod detail_pages;
mod dialog_widths;
#[cfg(tests_in = "screens")]
mod doctor_offers;
#[cfg(tests_in = "screens_windows")]
mod drafts;
#[cfg(tests_in = "screens")]
mod drawn_contrast;
#[cfg(tests_in = "screens_chat")]
mod fallback_round;
mod field_rings;
#[cfg(tests_in = "screens")]
mod fleet_lists;
#[cfg(tests_in = "screens")]
mod flows_elsewhere;
#[cfg(tests_in = "screens")]
mod focus_rings;
#[cfg(tests_in = "screens")]
mod gap_drag;
pub(crate) mod gpu;
#[cfg(tests_in = "screens_windows")]
mod history;
mod input_keys;
#[cfg(tests_in = "screens")]
mod input_settings;
pub(crate) mod kept_rows;
#[cfg(tests_in = "screens")]
mod key_caps;
pub(crate) mod layout_mode;
#[cfg(tests_in = "screens_windows")]
mod long_lists;
pub(crate) mod menus;
#[cfg(tests_in = "screens_chat")]
mod model_fallback;
#[cfg(tests_in = "screens_chat")]
mod model_labels;
mod model_marks;
#[cfg(tests_in = "screens_windows")]
mod mounted_budget;
#[cfg(tests_in = "screens_chat")]
mod moved_away;
#[cfg(tests_in = "screens_chat")]
mod newest_button;
#[cfg(tests_in = "screens")]
mod notes;
pub(crate) mod nothing_touches;
#[cfg(tests_in = "screens_windows")]
mod open_close;
#[cfg(tests_in = "screens")]
mod package_review;
#[cfg(tests_in = "screens_windows")]
mod pages;
mod paired_reads;
pub(crate) mod pane_cells;
#[cfg(tests_in = "screens_windows")]
mod pane_rings;
#[cfg(tests_in = "screens_chat")]
mod peer_reply;
#[cfg(tests_in = "screens")]
mod permission_results;
#[cfg(tests_in = "screens")]
mod place_writes;
#[cfg(tests_in = "screens")]
mod pointer_cursor;
#[cfg(tests_in = "screens")]
mod press_after_change;
#[cfg(tests_in = "screens")]
mod project_folder_scenes;
#[cfg(tests_in = "screens_windows")]
mod rail_dnd;
#[cfg(tests_in = "screens_windows")]
mod rail_filters;
#[cfg(tests_in = "screens_windows")]
mod rail_panels;
#[cfg(tests_in = "screens_windows")]
mod rail_reports;
#[cfg(tests_in = "screens")]
mod refresh_still;
#[cfg(tests_in = "screens")]
mod remote_builds;
#[cfg(tests_in = "screens")]
mod return_press;
mod runs_frames;
#[cfg(tests_in = "screens_windows")]
mod runs_journey;
#[cfg(tests_in = "screens")]
mod saved_choices;
#[cfg(tests_in = "screens_chat")]
mod server_fallback;
#[cfg(tests_in = "screens_windows")]
mod sessions_rail;
#[cfg(tests_in = "screens")]
mod spoken_names;
#[cfg(tests_in = "screens")]
mod stands_still;
#[cfg(tests_in = "screens")]
mod status;
#[cfg(tests_in = "screens_chat")]
mod step_far_away;
#[cfg(tests_in = "screens_chat")]
mod step_log_scrolled;
#[cfg(tests_in = "screens_chat")]
mod tool_live;
#[cfg(tests_in = "screens_windows")]
mod two_windows;
#[cfg(tests_in = "screens")]
mod voice;
#[cfg(tests_in = "screens_windows")]
mod window_boxes;
pub(crate) mod window_draws;
#[cfg(tests_in = "screens_windows")]
mod window_file;
#[cfg(tests_in = "screens_windows")]
mod window_gates;
#[cfg(tests_in = "screens_windows")]
mod window_reads;
#[cfg(tests_in = "screens")]
mod work_dialog;

/// Each test window holds this guard, including windows with custom setup.
/// Rune keeps warnings on the rendering thread, not on the runtime itself.
pub(crate) struct PaneWarnings(usize);

impl PaneWarnings {
    pub(crate) fn new() -> Self {
        Self(rune::memo::region_warnings().len())
    }
}

impl Drop for PaneWarnings {
    fn drop(&mut self) {
        // Rune already printed the warnings. A second panic would abort the
        // whole test process and hide the original failure.
        if std::thread::panicking() {
            return;
        }
        let warnings = rune::memo::region_warnings();
        let new = &warnings[self.0..];
        assert!(new.is_empty(), "stale kept panes:\n{}", new.join("\n"));
    }
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "stale kept panes:\nrune: region \"untracked-probe\"")]
fn the_window_guard_rejects_a_kept_pane_that_reads_a_plain_cell() {
    use std::cell::Cell;

    let _warnings = PaneWarnings::new();
    let spec = rune::AppSpec::new(
        "Warning probe",
        (100., 100.),
        || Cell::new(0),
        |n, _| {
            rune::memo::region("untracked-probe", || {
                rune::text(n.get().to_string()).key("untracked-probe")
            })
        },
    );
    let mut rt = rune::App::new(spec).headless_runtime((100., 100.), Env::new(false, 1.));
    rt.frame(0.);
    rt.update(|n, _| n.set(1));
    rt.frame(0.);
}

/// A debug build fails a window test on Rune's stale-region warning, and a
/// creature whose decode lands while Rune compares a kept region with a fresh
/// copy raises that warning falsely. So a test's window must hold no creature
/// still decoding, from before its first frame.
#[test]
fn a_test_window_starts_with_every_creature_decoded() {
    let _ = state::OPTIONS.set(Options {
        sample: true,
        ..Options::default()
    });
    let rt = crate::app().headless_runtime((838., 900.), Env::new(false, 1.));
    let (asked, decoded) = rt.state.creatures.asked_and_decoded();
    assert!(asked > 0, "the sample fleet has creatures to draw");
    assert_eq!(
        decoded, asked,
        "a creature is still decoding before the window's first frame"
    );
}

/// Makes `change` and draws one frame without its poll, so the frame takes
/// nothing new: a picture whose decode has finished since the last poll
/// stays unseen, as one does that finishes between a frame's poll and its
/// build. A debug build compares each region Rune keeps in that frame with
/// the same region built again; fails with Rune's words when one differs, a
/// region that read something its kept copy didn't. The caller checks that
/// what it means to test was kept.
pub(crate) fn assert_kept_fresh(rt: &mut Runtime<App>, change: impl FnOnce(&mut App), what: &str) {
    let before = rune::memo::region_warnings().len();
    rt.update(|s, _| {
        s.test_layout_only = true;
        change(s);
    });
    rt.invalidate();
    rt.frame(0.);
    rt.state.test_layout_only = false;
    let warnings = rune::memo::region_warnings();
    assert!(
        warnings.len() == before,
        "{what}: a kept region differs from the same region built again:\n{}",
        warnings[before..].join("\n")
    );
}

/// A real approval press checks the deadline independently of the clock
/// used to draw the window. Use the press clock to date simulated cards.
pub(crate) fn approval_time() -> i64 {
    now_ms()
}

/// A window on the design sample, as wide as a chat pane alone needs.
pub(crate) fn window() -> Runtime<App> {
    window_of((838., 900.))
}

/// A window on the design sample, `size` points wide and high.
pub(crate) fn window_of(size: (f32, f32)) -> Runtime<App> {
    window_at_scale(size, 1.)
}

/// A window like [`window_of`] whose state `before` changes ahead of its
/// first frame, as the app's own start does before Rune draws anything.
pub(crate) fn window_starting(size: (f32, f32), before: impl FnOnce(&mut App)) -> Runtime<App> {
    let _ = state::OPTIONS.set(Options {
        sample: true,
        ..Options::default()
    });
    let mut rt = crate::app().headless_runtime(size, Env::new(false, 1.));
    rt.set_wheel_glide(false);
    rt.update(|s, _| before(s));
    rt.frame(0.);
    rt
}

pub(crate) fn window_at_scale(size: (f32, f32), scale: f32) -> Runtime<App> {
    // Every test here asks for the sample, and the first to run sets it for
    // them all.
    let _ = state::OPTIONS.set(Options {
        sample: true,
        ..Options::default()
    });
    let mut rt = crate::app().headless_runtime(size, Env::new(false, scale));
    rt.set_wheel_glide(false);
    rt.frame(0.);
    rt
}

/// Reads the approval card open in the window to its end, and the text it
/// shows in a box of its own, as a person does before they allow it.
pub(crate) fn read_card(rt: &mut Runtime<App>) {
    use crate::panes::ask_dialog::sight;
    for _ in 0..60 {
        rt.frame(1. / 60.);
        let unread = |s: &App| s.windows.ids().into_iter().any(|id| sight::unread(s, id));
        if !unread(&rt.state) {
            // The answers are drawn as ones that can be pressed.
            settle(rt, 2);
            return;
        }
        rt.update(|_, tx| {
            for part in sight::SCROLLERS {
                tx.scroll_to_bottom_instant(part);
            }
        });
    }
    panic!("the end of the card never came into sight");
}

/// Reads the form open in the window to its last question and goes back to its
/// top, as a person may before they answer it.
pub(crate) fn read_form(rt: &mut Runtime<App>) {
    use crate::panes::ask_dialog::form_sight;
    for _ in 0..60 {
        settle(rt, 2);
        let mut read = false;
        rt.update(|s, tx| read = form_sight::scroll_for_tests(s, tx));
        if read {
            settle(rt, 2);
            return;
        }
    }
    panic!("the last question never came into sight");
}

/// Where the element with `key` is drawn: x, y, width and height.
pub(crate) fn rect_of(rt: &Runtime<App>, key: &str) -> Option<[f32; 4]> {
    rt.elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some(key) && !element.exiting)
        .map(|element| element.rect)
}

/// Checks that the text field `key`, taller than its one line of text,
/// draws that line, and the placeholder with it, in the middle of its box.
/// Rune puts the line at the top of a taller box unless the field asks for
/// the middle (`.align_y(rune::Align::Center)`), which leaves the words
/// sitting high.
pub(crate) fn assert_line_in_the_middle(rt: &Runtime<App>, key: &str) {
    let [_, y, _, h] = rect_of(rt, key).unwrap_or_else(|| panic!("the field {key} is drawn"));
    let line = rt
        .text_line(key, 0)
        .unwrap_or_else(|| panic!("the field {key} has its first line"));
    let [_, line_y, _, line_h] = line.rect;
    let off = (line_y + line_h / 2.) - (y + h / 2.);
    assert!(
        off.abs() <= 1.,
        "the middle of {key}'s line is {off} pt from the middle of its box"
    );
}

/// Whether pane `id` is drawn on the recessed sheet, the darker one a list
/// of cards sits on, and not the ordinary one.
pub(crate) fn recessed(rt: &Runtime<App>, id: u64) -> bool {
    let sheet = rt
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some(&pane_key(id)) && !element.exiting)
        .expect("the pane is drawn");
    sheet.fill == rt.state.palette.recessed
}

/// How far down the window the words `words` are drawn, if they are.
pub(crate) fn top_of(rt: &Runtime<App>, words: &str) -> Option<f32> {
    rt.elements()
        .into_iter()
        .find(|element| element.text.as_deref() == Some(words) && !element.exiting)
        .map(|element| element.rect[1].round())
}

/// Where the control a screen reader calls `label` is drawn.
pub(crate) fn labelled(rt: &Runtime<App>, label: &str) -> Option<[f32; 4]> {
    rt.elements()
        .into_iter()
        .find(|element| {
            element.label.as_deref() == Some(label) && element.focusable && !element.exiting
        })
        .map(|element| element.rect)
}

/// Whether something is called `label`, also what can't be pressed now.
pub(crate) fn is_named(rt: &Runtime<App>, label: &str) -> bool {
    let named =
        |element: &rune::ElementInfo| element.label.as_deref() == Some(label) && !element.exiting;
    rt.elements().iter().any(named)
}

/// Whether `element` is the control that shows `words`. In a list its spoken
/// name goes on with the thing it acts on: "Remove work laptop", "Try again:
/// work laptop".
pub(crate) fn offers(element: &rune::ElementInfo, words: &str) -> bool {
    let label = element.label.as_deref().unwrap_or_default();
    let after = label.strip_prefix(words.trim_end_matches('…'));
    !element.exiting && (label == words || after.is_some_and(|after| after.starts_with([' ', ':'])))
}

/// The place among `elements` of the control that shows `words`: one with just
/// that name, or else the first whose name goes on ([`offers`]).
pub(crate) fn offering(elements: &[rune::ElementInfo], words: &str) -> Option<usize> {
    let exact = |e: &rune::ElementInfo| !e.exiting && e.label.as_deref() == Some(words);
    elements
        .iter()
        .position(exact)
        .or_else(|| elements.iter().position(|e| offers(e, words)))
}

/// Where the control that shows `words` is drawn ([`offering`]).
pub(crate) fn offered(rt: &Runtime<App>, words: &str) -> Option<[f32; 4]> {
    let mut elements = rt.elements();
    elements.retain(|element| element.focusable);
    offering(&elements, words).map(|at| elements[at].rect)
}

/// A click in the middle of `rect`, and the frame after it.
pub(crate) fn click(rt: &mut Runtime<App>, rect: [f32; 4]) {
    let (x, y) = (rect[0] + rect[2] / 2., rect[1] + rect[3] / 2.);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.);
}

/// A click in the middle of `rect` as a person makes it: the button stays
/// down for some frames, and what they draw anew mustn't take the control
/// away under the pointer.
pub(crate) fn held_click(rt: &mut Runtime<App>, rect: [f32; 4]) {
    let (x, y) = (rect[0] + rect[2] / 2., rect[1] + rect[3] / 2.);
    rt.pointer_move(x, y);
    rt.frame(1. / 60.);
    rt.pointer_down(x, y);
    settle(rt, 5);
    rt.pointer_up(x, y);
    settle(rt, 4);
}

pub(crate) fn middle(rt: &mut Runtime<App>, [x, y, w, h]: [f32; 4]) {
    let (x, y) = (x + w / 2., y + h / 2.);
    rt.button_down(x, y, rune::PointerButton::Middle);
    rt.button_up(x, y, rune::PointerButton::Middle);
    settle(rt, 3);
}

#[test]
fn notifications_off_crosses_the_needs_bell_and_explains_without_renaming_it() {
    let mut rt = window_of((1728., 1080.));
    let label = alfonso_core::panes::approvals_panel::ask_label(rt.state.model.asks_total());
    let check = |rt: &Runtime<App>, glyph: &str, help: Option<&str>| {
        let button = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("asks"))
            .unwrap();
        assert_eq!(button.role, "button");
        assert_eq!(button.label.as_deref(), Some(label.as_str()));
        assert_eq!(button.help.as_deref(), help);
        assert!(rect_of(rt, glyph).is_some());
    };
    check(&rt, "asks-bell", None);
    assert!(rect_of(&rt, "asks-bell-off").is_none());
    rt.update(|s, _| *s.notifications_off = true);
    settle(&mut rt, 2);
    check(
        &rt,
        "asks-bell-off",
        Some("Notifications are off for Alfonso in the system’s settings"),
    );
    assert!(rect_of(&rt, "asks-bell").is_none());
}

/// The Return key, with the platform's shortcut key held or not, and the
/// frame after it.
pub(crate) fn press_return(rt: &mut Runtime<App>, shortcut: bool) {
    rt.key(KeyEvent {
        key: Key::Enter,
        mods: Mods {
            cmd: shortcut,
            ..Mods::default()
        },
    });
    rt.frame(0.);
}

/// A press and release of Return on the person's keyboard. `press_return`
/// sends only the logical key, so the device may ask the person to confirm
/// the action before it goes ahead.
pub(crate) fn physical_return(rt: &mut Runtime<App>) {
    physical_return_with(rt, Mods::default());
}

fn physical_return_with(rt: &mut Runtime<App>, mods: Mods) {
    for pressed in [true, false] {
        queue_physical_key(
            rt,
            KeyEvent {
                key: Key::Enter,
                mods,
            },
            pressed,
            false,
        );
        rt.frame(0.);
    }
}

/// Leave the frame to the caller so a key can arrive at an exact dwell
/// boundary, or repeat while it is still down.
fn queue_physical_key(rt: &mut Runtime<App>, event: KeyEvent, pressed: bool, repeat: bool) {
    let (key, letter) = match &event.key {
        Key::Enter => (rune::PhysicalKeyCode::Enter, None),
        Key::Text(s) if s == "s" => (rune::PhysicalKeyCode::KeyS, Some('s')),
        _ => panic!("no physical key for {:?}", event.key),
    };
    rt.physical_key_input(
        rune::PhysicalInput::Key {
            key,
            mods: event.mods,
            text: None,
            consumed_mods: Mods::default(),
            pressed,
            repeat,
        },
        event,
        letter,
    );
}

/// Draws `frames` frames a sixtieth of a second apart, so whatever is
/// moving comes to rest.
pub(crate) fn settle(rt: &mut Runtime<App>, frames: usize) {
    for _ in 0..frames {
        rt.frame(1. / 60.);
    }
}

/// Stop the sample chat’s spinners before checking an app timer. Rune
/// reports the earliest of both kinds of wake, so the spinner’s next tick
/// would hide a later app deadline even in a window that needs no rebuild.
pub(crate) fn quiet_motion(rt: &mut Runtime<App>) {
    rt.set_system_reduced_motion(true);
    rt.frame(0.);
    assert!(rt.reduced_motion());
}

/// Whether the last frame asked Rune for the next one at once: a wake it
/// asked for is already due by that frame's clock. A window at rest draws
/// a frame only when something asks for it, so a test that steps one more
/// frame stands for the window only when this holds.
pub(crate) fn next_frame_due(rt: &Runtime<App>) -> bool {
    let clock = rt.state.gate_clock;
    rt.wake_deadline().is_some_and(|due| due <= clock)
}

/// Draws frames a sixtieth of a second apart until the scroll viewport
/// `view` follows its end again, as it does once a glide there lands, and
/// one more for what the landing shows. Returns how many frames the glide
/// took; fails if it hasn't landed within a second and a half.
pub(crate) fn glide_to_end(rt: &mut Runtime<App>, view: &str) -> usize {
    for frame in 1..=90 {
        rt.frame(1. / 60.);
        if rt.scroll_pinned(view) == Some(true) {
            rt.frame(1. / 60.);
            return frame;
        }
    }
    panic!("{view} did not come to its end");
}

// The window's body lands every change at once. Closing the menu changes
// the width of the menu and of every pane beside it, and all of it must be
// in place on the frame after the key, with nothing still on its way.
#[test]
fn closing_the_menu_lands_in_one_frame() {
    let mut rt = window();
    let open = rect_of(&rt, "rail").expect("the menu is drawn");
    rt.key(KeyEvent {
        key: Key::Command('\\'),
        mods: Mods::default(),
    });
    rt.frame(0.);
    let at_once = rect_of(&rt, "rail").expect("the menu is drawn");
    assert!(
        at_once[2] < open[2],
        "the menu closed: {open:?} to {at_once:?}"
    );
    settle(&mut rt, 40);
    assert_eq!(
        rect_of(&rt, "rail"),
        Some(at_once),
        "the menu went on moving after the frame it closed in"
    );
}

// Rooms lays out its list, the room and its members side by side. The title
// bar's count opens Asks; the button at the foot of the rail opens Settings.
#[test]
fn rooms_has_its_panes_and_the_buttons_open_asks_and_settings() {
    // Tall enough for every place to stand on the rail; in a shorter window
    // the last ones, Settings among them, fold into More, which these tests
    // aren't about.
    let mut rt = window_of((1400., 1080.));
    let showing = |rt: &mut Runtime<App>| {
        let mut title = String::new();
        rt.update(|s, _| title = s.view_of(crate::state::FIRST).title().to_string());
        title
    };

    let rooms = rect_of(&rt, "place-Rooms").expect("Rooms is on the rail");
    click(&mut rt, rooms);
    settle(&mut rt, 2);
    assert_eq!(showing(&mut rt), "Rooms");
    let panes: Vec<[f32; 4]> = (1..=3)
        .map(|id| rect_of(&rt, &crate::holder::pane_key(id)).expect("three panes"))
        .collect();
    assert!(rect_of(&rt, &crate::holder::pane_key(4)).is_none());
    assert!(
        panes[0][0] < panes[1][0] && panes[1][0] < panes[2][0],
        "side by side: {panes:?}"
    );
    assert!(
        panes[1][2] > panes[0][2] && panes[1][2] > panes[2][2],
        "the room is the widest: {panes:?}"
    );

    let count = rect_of(&rt, "asks").expect("the sample fleet has asks waiting");
    click(&mut rt, count);
    settle(&mut rt, 2);
    assert_eq!(showing(&mut rt), "Asks");
    assert!(rect_of(&rt, &crate::holder::pane_key(1)).is_some());
    assert!(
        rect_of(&rt, &crate::holder::pane_key(2)).is_none(),
        "one pane across the place"
    );

    let settings = rect_of(&rt, "open-settings").expect("Settings is at the rail's foot");
    click(&mut rt, settings);
    settle(&mut rt, 2);
    assert_eq!(showing(&mut rt), "Settings");
}

// History read from before a chat's first message is put in front of its
// rows. The rows in sight must stay where they are: the person is reading
// them.
#[test]
fn older_rows_put_in_front_leave_what_is_in_sight_where_it_is() {
    let mut rt = window();
    let agent = crate::rail::order(&rt.state.model, None)[0].id.clone();
    // The chat starts as its newest third, as a chat opens with its newest
    // page, at the level that shows every row.
    let mut whole = sample::named("whole").unwrap().items;
    let newest = whole.split_off(whole.len() * 2 / 3);
    let id = agent.clone();
    rt.update(move |s, _| {
        s.show_alone(id.clone());
        s.chat_pick(crate::state::FIRST, &id, Level::Everything);
        let chat = s.chats.get_mut(&id).unwrap();
        chat.replace(newest, false, String::new());
    });
    rt.frame(0.);
    settle(&mut rt, 2);
    // Away from the chat's end, which the list would otherwise follow.
    rt.wheel(419., 400., 300.);
    settle(&mut rt, 30);
    let chat = rt
        .state
        .chat_reader(crate::state::FIRST, 2, &agent)
        .unwrap();
    let (rows, sight) = (chat.row_keys().len(), chat.in_sight());
    assert!(
        sight.end < rows,
        "the list left its end: rows {sight:?} of {rows}"
    );
    // What the person is reading: the longest line in the middle of the
    // window that is drawn only once. It is found by its words and not by
    // its row's key, so the test still tells the truth if the keys are what
    // went wrong.
    let drawn = rt.elements();
    let (words, before) = drawn
        .iter()
        .filter(|element| !element.exiting && (150. ..750.).contains(&element.rect[1]))
        .filter_map(|element| Some((element.text.clone()?, element.rect[1].round())))
        .filter(|(words, _)| {
            let same = drawn
                .iter()
                .filter(|other| other.text.as_ref() == Some(words));
            same.count() == 1
        })
        .max_by_key(|(words, _)| words.len())
        .expect("a line of the chat is in sight");

    let id = agent.clone();
    rt.update(move |s, _| {
        let all = sample::named("whole").unwrap().items;
        let chat = s.chats.get_mut(&id).unwrap();
        chat.replace(all, false, String::new());
    });
    rt.frame(0.);
    let chat = rt
        .state
        .chat_reader(crate::state::FIRST, 2, &agent)
        .unwrap();
    assert!(
        chat.row_keys().len() > rows,
        "the older rows were put in front"
    );
    // None here means the line is no longer drawn at all.
    assert_eq!(
        top_of(&rt, &words),
        Some(before),
        "the line {words:?} moved when older rows came"
    );
    settle(&mut rt, 40);
    assert_eq!(
        top_of(&rt, &words),
        Some(before),
        "the line {words:?} drifted after older rows came"
    );
}

// A long message is written in a box that grows upward with it, up to half
// the pane. The box used to stop at eight lines and scroll its words while
// most of the pane above it stayed in sight.
#[test]
fn the_chats_message_box_grows_with_a_long_message_up_to_half_its_pane() {
    let mut rt = window();
    let agent = crate::rail::order(&rt.state.model, None)[0].id.clone();
    let id = agent.clone();
    rt.update(move |s, _| s.show_alone(id));
    settle(&mut rt, 2);
    let pane = rt
        .state
        .view_of(crate::state::FIRST)
        .root
        .panes()
        .into_iter()
        .find(|(_, component)| *component == crate::views::Component::Chat)
        .expect("the page's chat pane")
        .0;
    // The whole box, with its row of controls: the field inside it is as
    // tall as its words whether or not the box shows them all.
    let whole = crate::chat::pane::prompt_key(pane);
    let height = |rt: &Runtime<App>| rect_of(rt, &whole).expect("the message box")[3];
    let draft = |rt: &mut Runtime<App>, lines: usize| {
        let words = (1..=lines)
            .map(|line| format!("Line {line}"))
            .collect::<Vec<_>>()
            .join("\n");
        let id = agent.clone();
        rt.update(move |s, _| {
            let mut draft = s.chat_draft(crate::state::FIRST, &id);
            draft.clear();
            draft.insert(&words);
        });
        settle(rt, 6);
    };
    let pane_height = rect_of(&rt, &crate::holder::pane_key(pane)).expect("the pane")[3];
    assert!(
        pane_height > 600.,
        "the test needs a pane with room for fourteen lines, not {pane_height}"
    );

    draft(&mut rt, 1);
    let one = height(&rt);
    draft(&mut rt, 14);
    let fourteen = height(&rt);
    assert!(
        fourteen - one >= 13. * 17.5 - 1.,
        "fourteen lines grew the box by {} points, less than thirteen lines",
        fourteen - one
    );

    draft(&mut rt, 80);
    let most = height(&rt);
    assert!(
        most > fourteen,
        "a longer message did not grow the box further"
    );
    assert!(
        most - one <= pane_height * 0.5,
        "the box grew by {} points in a pane {pane_height} tall",
        most - one
    );
}

// A message speaks for the person, so it leaves only on a press or a key
// that the input gate lets through, and once for each. The window here is
// on the design sample, which sends nothing: a message that passed the gate
// shows at the chat's end as one that couldn't be sent, and that is how the
// test sees it pass.
#[test]
fn a_message_leaves_only_through_the_input_gate_and_once() {
    let mut rt = window();
    let agent = crate::rail::order(&rt.state.model, None)[0].id.clone();
    let name = rt.state.agent(&agent).expect("a Fonso").name.clone();
    let id = agent.clone();
    rt.update(move |s, _| s.show_alone(id));
    let write = |rt: &mut Runtime<App>, words: &'static str| {
        let id = agent.clone();
        rt.update(move |s, _| s.chat_draft(crate::state::FIRST, &id).insert(words));
        settle(rt, 2);
    };
    let sent = |rt: &Runtime<App>| rt.state.data.outbox.sent.len();
    let draft = |rt: &Runtime<App>| rt.state.composer(&agent).unwrap().draft.text.clone();
    let send = |rt: &Runtime<App>| rect_of(rt, "send").expect("the way to send is drawn");

    // The window has not been active and still for the gate's half second,
    // so nothing passes: the words stay in the message box.
    write(&mut rt, "Is the release ready?");
    let at = send(&rt);
    click(&mut rt, at);
    assert_eq!(
        sent(&rt),
        0,
        "a message left that the input gate did not allow"
    );
    assert_eq!(draft(&rt), "Is the release ready?");

    // From here the gate lets a press through, as it does after that wait.
    rt.update(|s, _| *s.windows.first_mut().gate = Gate::settled(crate::gate::now(s)));
    let message_box = labelled(&rt, &format!("Message {name}")).expect("the message box");
    click(&mut rt, message_box);
    queue_physical_key(&mut rt, Key::Enter.into(), true, false);
    rt.frame(0.);
    assert_eq!(sent(&rt), 1, "Return sends");
    assert_eq!(draft(&rt), "", "the words left the message box");
    // In the one frame the key drew: a window at rest draws no other. The
    // design sample sends nothing, so the message couldn't be sent, and
    // says why on a line of its own.
    let lines: Vec<String> = rt
        .elements()
        .into_iter()
        .filter(|element| !element.exiting)
        .filter_map(|element| element.text)
        .collect();
    let shown = |words: &str| {
        assert!(
            top_of(&rt, words).is_some(),
            "the message shows at the chat's end with how it stands ({words:?}); \
             the window's last words: {:?}",
            &lines[lines.len().saturating_sub(12)..]
        );
    };
    shown(alfonso_core::wire::unsent::COULDNT_BE_SENT);
    shown("This is sample data, so nothing is sent.");
    queue_physical_key(&mut rt, Key::Enter.into(), false, false);
    rt.frame(0.);
    // The message box is empty, so there is nothing more to send.
    physical_return(&mut rt);
    assert_eq!(sent(&rt), 1, "an empty message box sent something");

    // Return with the shortcut key sends too.
    write(&mut rt, "And the notes?");
    physical_return_with(&mut rt, input_keys::command_return().mods);
    assert_eq!(sent(&rt), 2, "Return with the shortcut key sends");

    // A click on the way to send sends. A click that follows it at once in
    // the same place is the second of a double click, and that is not a
    // press: words written between the two stay where they are.
    write(&mut rt, "One");
    let at = send(&rt);
    click(&mut rt, at);
    assert_eq!(sent(&rt), 3, "a click sends");
    write(&mut rt, "Two");
    click(&mut rt, at);
    assert_eq!(sent(&rt), 3, "the second click of a double click sent");
    assert_eq!(draft(&rt), "Two");

    // Delete puts a message away, and sends nothing.
    let gone = rt.state.data.outbox.sent[0].id.clone();
    let delete = rect_of(&rt, &format!("sent-delete-{gone}")).expect("Delete is offered");
    assert!(
        rect_of(&rt, &format!("sent-edit-{gone}")).is_some(),
        "Edit is offered"
    );
    click(&mut rt, delete);
    assert_eq!(sent(&rt), 2, "Delete put the message away");
    assert_eq!(rect_of(&rt, &format!("sent-delete-{gone}")), None);
}

fn running_composer() -> (Runtime<App>, String, alfonso_core::wire::transcript::Key) {
    let mut rt = window();
    let agent = crate::rail::order(&rt.state.model, None)[0].id.clone();
    let mut key = None;
    rt.update(|s, _| {
        s.show_alone(agent.clone());
        key = Some(crate::chat::scenes::running_turn(s, &agent));
    });
    settle(&mut rt, 2);
    (rt, agent, key.unwrap())
}

/// The recorded newest page of the running chat as its watch would bring
/// it, with its three replies and the model that answers next, with the run
/// in `state` and the session `activity`.
fn recorded_page(state: &str, activity: &str) -> serde_json::Value {
    let recorded = include_str!("../fixtures/phone-session-facts-v4/newest-page-model.json");
    let mut page: serde_json::Value = serde_json::from_str(recorded).unwrap();
    page["lastRun"]["state"] = state.into();
    page["activity"] = activity.into();
    // Its runner recorded no reply methods. Chat Views says of such replies which
    // spoke to the person, and these did.
    for message in page["messages"].as_array_mut().unwrap() {
        if message["role"] == "assistant" {
            message["replyMethod"] = "text".into();
        }
    }
    page
}

/// A running chat that holds its recorded page: [`running_composer`] with
/// the page's messages and model, not the session's facts alone.
fn running_chat() -> (Runtime<App>, String, alfonso_core::wire::transcript::Key) {
    let (mut rt, agent, key) = running_composer();
    rt.update(|s, _| {
        let page = recorded_page("active", "busy");
        s.data.hold_chat_page(&key, &page);
    });
    settle(&mut rt, 4);
    (rt, agent, key)
}

/// Lets every word that came appear, for a test that isn't about their pace.
fn all_words_out(rt: &mut Runtime<App>) {
    let at = rt.state.test_reveal_at;
    let at = at.unwrap_or_else(std::time::Instant::now);
    rt.state.test_reveal_at = Some(at + std::time::Duration::from_secs(600));
    for _ in 0..3 {
        rt.invalidate();
        rt.frame(0.);
    }
}

/// The pointer goes down in the middle of `rect` and stays down.
fn press_and_hold(rt: &mut Runtime<App>, rect: [f32; 4]) {
    let (x, y) = (rect[0] + rect[2] / 2., rect[1] + rect[3] / 2.);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(0.);
}

/// The pointer comes up in the middle of `rect`.
fn let_go(rt: &mut Runtime<App>, rect: [f32; 4]) {
    rt.pointer_up(rect[0] + rect[2] / 2., rect[1] + rect[3] / 2.);
    rt.frame(0.);
}

/// `seconds` on the window's clock, a twentieth of a second a frame.
fn pass(rt: &mut Runtime<App>, seconds: f64) {
    for _ in 0..(seconds * 20.).round() as usize {
        rt.frame(0.05);
    }
}

fn composer_stop(rt: &Runtime<App>) -> [f32; 4] {
    rect_of(rt, "stop").expect("Stop is drawn")
}

#[test]
fn a_stoppable_turn_puts_stop_only_in_the_empty_composers_trailing_place() {
    let (rt, _, _) = running_composer();
    let nodes = rt.elements();
    let stop: Vec<_> = nodes
        .iter()
        .filter(|node| node.key.as_deref() == Some("stop"))
        .collect();
    assert_eq!(stop.len(), 1);
    assert_eq!(
        stop[0]
            .parent
            .and_then(|parent| nodes[parent].key.as_deref()),
        Some("composer-buttons")
    );
    assert_eq!(stop[0].label.as_deref(), Some("Hold to stop"));
    assert!(
        rect_of(&rt, "now").is_some(),
        "the working row is still drawn"
    );
    assert!(rect_of(&rt, "send").is_none());
    assert!(rect_of(&rt, "send-after-turn").is_none());
}

// A reply that waits for its runner to restart goes on by itself, but the
// person may end it instead of waiting: the chat says why it waits, and the
// message box offers Stop as for a running turn.
#[test]
fn a_reply_waiting_for_its_runner_to_restart_offers_stop() {
    let (mut rt, _, key) = running_composer();
    let recorded: serde_json::Value = serde_json::from_str(include_str!(
        "../fixtures/phone-reader-restart-resume-v1/01-details-paused.json"
    ))
    .unwrap();
    // The recorded chat's newest page, as its watch brings it while the run
    // waits for the restart.
    let mut page = recorded_page("paused", "busy");
    page["lastRun"] = recorded["result"]["lastRun"].clone();
    rt.update(|s, _| {
        s.data.hold_chat_page(&key, &page);
        // The sample window draws its own chats; this one draws the
        // recorded chat instead, as the window shows a live one.
        s.project_recorded_chat();
    });
    settle(&mut rt, 4);
    assert!(
        top_of(&rt, "Waiting for the Fonso\u{2019}s runner to restart.").is_some(),
        "the chat doesn't say why the reply waits"
    );
    let stop = rt
        .elements()
        .into_iter()
        .find(|e| !e.exiting && e.key.as_deref() == Some("stop"));
    assert_eq!(
        stop.and_then(|e| e.label).as_deref(),
        Some("Hold to stop"),
        "no Stop while the reply waits"
    );
}

// The message box names the model that answers with its provider and its
// reasoning effort, as the chat's own server reports them for a session no
// runner record covers.
#[test]
fn the_message_box_names_the_models_provider_and_effort() {
    let (mut rt, _, _) = running_chat();
    model_marks::wait_for_words(&mut rt, "Claude Opus 4.1 · thinking");
    let text_of = |key: &str| {
        rt.elements()
            .into_iter()
            .find(|e| !e.exiting && e.key.as_deref() == Some(key))
            .and_then(|e| e.text)
    };
    assert_eq!(text_of("model-provider").as_deref(), Some("Anthropic"));
    assert!(rect_of(&rt, "model-mark").is_some());
}

// A piece of work's title is a sentence. Beside the mark it was cut to two
// short lines of a narrow place while the row's wide column held a word or
// two. It stands over the row's words, whole, on one line. The name of a
// room is short and stays beside its mark.
#[test]
fn a_works_title_stands_over_the_rows_words_and_a_rooms_name_beside_its_mark() {
    let mut rt = window();
    let agent = crate::rail::order(&rt.state.model, None)[0].id.clone();
    rt.update(|s, _| s.show_alone(agent.clone()));
    settle(&mut rt, 4);
    let starting = |words: &str| {
        rt.elements()
            .into_iter()
            .find(|e| !e.exiting && e.text.as_deref().is_some_and(|t| t.starts_with(words)))
            .map(|e| e.rect)
            .unwrap_or_else(|| panic!("no text starts with {words:?}"))
    };
    let mark = starting("Work delivered");
    let title = starting("What the shop's calendar tool can do now");
    let words = starting("The write-up is done");
    assert_eq!(title[0], words[0], "the title starts where the words do");
    assert!(mark[0] < title[0], "the title is not beside the mark");
    assert_eq!(title[3], 18., "the title is on one line");
    assert_eq!(title[1] + title[3], words[1], "the words follow under it");
    // A room's name is a name.
    let room = starting("#shop-notices");
    let posts = starting("9 posts");
    assert_eq!(room[0], starting("Rooms")[0]);
    assert!(room[0] < posts[0]);
}

// A chat follows its end. When a reply finishes, the line that says the
// Alfonso works goes; if its room went with it, every message would drop by
// the line's height at that moment.
#[test]
fn nothing_in_the_chat_moves_when_a_turn_ends_and_the_working_line_goes() {
    // The built-in sample's chat, in the middle of a turn.
    let mut rt = window();
    let agent = crate::rail::order(&rt.state.model, None)[0].id.clone();
    rt.update(|s, _| s.show_alone(agent.clone()));
    settle(&mut rt, 4);
    let now = rect_of(&rt, "now").expect("the working line is drawn");
    // Every text above the line, in the chat's column.
    let above = |rt: &Runtime<App>| -> Vec<(String, [f32; 4])> {
        rt.elements()
            .into_iter()
            .filter(|e| !e.exiting && e.rect[0] >= now[0] && e.rect[1] + e.rect[3] <= now[1])
            .filter_map(|e| Some((e.text?, e.rect)))
            .collect()
    };
    let before = above(&rt);
    assert!(
        before.iter().any(|(_, rect)| rect[1] > 200.),
        "the chat drew no messages: {before:?}"
    );
    rt.update(|s, _| s.chats.get_mut(&agent).unwrap().end_turn());
    settle(&mut rt, 4);
    assert!(rect_of(&rt, "now").is_none(), "the turn did not end");
    assert_eq!(above(&rt), before);
}

#[test]
fn text_quotes_and_a_staged_file_each_bring_send_back_until_the_box_is_empty() {
    let (mut rt, agent, _) = running_composer();
    let at = composer_stop(&rt);
    let send = |rt: &Runtime<App>| {
        assert!(rect_of(rt, "stop").is_none(), "a draft still offered Stop");
        assert_eq!(labelled(rt, "Add to this turn"), Some(at));
        assert!(labelled(rt, "Send after this turn").is_some());
    };
    let field = labelled(
        &rt,
        &format!("Message {}", rt.state.agent(&agent).unwrap().name),
    )
    .unwrap();
    click(&mut rt, field);
    rt.paste_content(rune::ClipboardContent::new("New words"));
    rt.frame(0.);
    send(&rt);
    rt.update(|s, _| {
        s.set_chat_draft(&agent, Default::default());
    });
    rt.frame(0.);
    assert_eq!(composer_stop(&rt), at);
    rt.update(|s, _| {
        assert!(
            s.chat_box_mut(crate::state::FIRST, &agent)
                .unwrap()
                .editor
                .draft
                .add("Earlier words")
        );
        s.publish_chat_draft(crate::state::FIRST, &agent);
    });
    rt.frame(0.);
    send(&rt);
    rt.update(|s, _| {
        s.set_chat_draft(&agent, Default::default());
    });
    rt.frame(0.);
    assert_eq!(composer_stop(&rt), at);
    rt.update(|s, _| chat_files::stage(s, &agent, "Only a file.txt"));
    rt.frame(0.);
    send(&rt);
    rt.update(|s, _| s.composer_mut(&agent).unwrap().files.staged.clear());
    rt.frame(0.);
    assert_eq!(composer_stop(&rt), at);
    assert!(rect_of(&rt, "send").is_none());
}

#[test]
fn without_a_stoppable_turn_the_composers_trailing_place_holds_send() {
    let mut idle = window();
    let agent = crate::rail::order(&idle.state.model, None)[0].id.clone();
    idle.update(move |s, _| s.show_alone(agent));
    idle.frame(0.);
    assert!(labelled(&idle, "Send").is_some());
    assert!(rect_of(&idle, "stop").is_none());

    let (mut rt, _, key) = running_composer();
    rt.update(|s, _| {
        let mut page = crate::chat::scenes::running_page();
        page["sender"] = serde_json::json!({"interrupt": false, "modes": [], "promote": false});
        crate::chat::scenes::hold_page(s, &key, &page);
    });
    settle(&mut rt, 2);
    assert!(rt.state.data.chat_now(&key).unwrap().busy());
    assert!(labelled(&rt, "Send").is_some());
    assert!(rect_of(&rt, "stop").is_none());
}

#[test]
fn an_unanswered_stop_is_dimmed_and_inert_then_confirmation_restores_send() {
    use alfonso_core::wire::transcript::Stopped;

    let (mut rt, agent, key) = running_composer();
    let fill = |rt: &Runtime<App>| {
        rt.elements()
            .into_iter()
            .find(|node| node.key.as_deref() == Some("stop-square"))
            .unwrap()
            .fill
    };
    assert_eq!(fill(&rt), rt.state.palette.ink_2);
    let mut request = None;
    rt.update(|s, _| {
        *s.windows.first_mut().gate = Gate::settled(crate::gate::now(s));
        request = Some(s.data.stops.entry(key.clone()).or_default().begin("r1"));
    });
    rt.frame(0.);
    let at = composer_stop(&rt);
    let label = |rt: &Runtime<App>| {
        rt.elements()
            .into_iter()
            .find(|node| node.key.as_deref() == Some("stop"))
            .unwrap()
            .label
    };
    assert_eq!(label(&rt).as_deref(), Some("Stopping"));
    assert!(rect_of(&rt, "send").is_none());
    assert_eq!(fill(&rt), rt.state.palette.ink_4);
    press_and_hold(&mut rt, at);
    pass(&mut rt, 3.5);
    let_go(&mut rt, at);
    assert!(rt.state.chat_stop_operations.is_empty());
    assert_eq!(
        rt.state.stop_look(crate::state::FIRST, &agent).progress,
        None
    );
    assert_eq!(label(&rt).as_deref(), Some("Stopping"));
    rt.update(|s, _| {
        s.data
            .stops
            .get_mut(&key)
            .unwrap()
            .answer(&request.unwrap(), Ok(Stopped::Stopped));
    });
    rt.frame(0.);
    assert_eq!(rect_of(&rt, "send"), Some(at));
    assert!(rect_of(&rt, "stop").is_none());
}

/// The message box's Stop is drawn by the hold disc it shares with a
/// Shells row and the call dialog: still a 30-point grey disc with a
/// 10-point square in its middle, and a darker disc growing behind the
/// square while it is held.
#[test]
fn the_composer_stop_keeps_its_disc_square_and_growing_hold() {
    let (mut rt, _, _) = running_composer();
    let node = |rt: &Runtime<App>, key: &str| {
        rt.elements()
            .into_iter()
            .find(|node| !node.exiting && node.key.as_deref() == Some(key))
            .unwrap()
    };
    let p = *rt.state.palette;
    let stop = node(&rt, "stop");
    assert_eq!([stop.rect[2], stop.rect[3]], [30., 30.]);
    assert_eq!(stop.fill, p.sheet_3);
    let square = node(&rt, "stop-square");
    assert_eq!([square.rect[2], square.rect[3]], [10., 10.]);
    assert_eq!(
        [square.rect[0] - stop.rect[0], square.rect[1] - stop.rect[1]],
        [10., 10.]
    );
    assert_eq!(square.fill, p.ink_2);
    let held = |rt: &Runtime<App>| {
        rt.elements()
            .into_iter()
            .filter(|node| !node.exiting && node.fill == p.ink.alpha(0.45))
            .find(|node| {
                node.rect[0] >= stop.rect[0] && node.rect[0] + node.rect[2] <= stop.rect[0] + 30.
            })
            .map(|node| node.rect[2])
    };
    assert_eq!(held(&rt), None);
    rt.update(|s, _| *s.windows.first_mut().gate = Gate::settled(crate::gate::now(s)));
    let at = composer_stop(&rt);
    press_and_hold(&mut rt, at);
    pass(&mut rt, 0.75);
    let width = held(&rt).expect("no disc grows while Stop is held");
    assert!((12.0..18.0).contains(&width), "half the hold: {width}");
    let_go(&mut rt, at);
}

#[test]
fn stop_acts_only_after_a_second_and_a_half_and_only_through_the_input_gate() {
    use alfonso_core::wire::stop::{self, StopControl};

    let (mut rt, agent, key) = running_composer();
    let ready = rt.state.stop_look(crate::state::FIRST, &agent);
    assert_eq!(ready.control, Some(StopControl::Ready));
    let at = composer_stop(&rt);
    press_and_hold(&mut rt, at);
    pass(&mut rt, 3.5);
    let_go(&mut rt, at);
    assert_eq!(
        rt.state.stop_look(crate::state::FIRST, &agent),
        ready,
        "a hold started without a gate pass"
    );
    assert!(rt.state.chat_stop_operations.is_empty());

    rt.update(|s, _| *s.windows.first_mut().gate = Gate::settled(crate::gate::now(s)));
    press_and_hold(&mut rt, at);
    pass(&mut rt, 1.45);
    assert!(
        rt.state.chat_stop_operations.is_empty(),
        "stopped before a second and a half"
    );
    pass(&mut rt, 0.25);
    assert_eq!(
        rt.state.chat_stop_operations,
        [stop::operation(&key.1, "r1")]
    );
    let failed = rt.state.stop_look(crate::state::FIRST, &agent);
    assert_eq!(failed.control, Some(StopControl::Ready));
    assert_eq!(
        failed.failed.as_deref(),
        Some("Not stopped: there is no link to CortexKit.")
    );
    assert!(top_of(&rt, failed.failed.as_deref().unwrap()).is_some());
    let_go(&mut rt, at);
    pass(&mut rt, 0.5);
    assert_eq!(rt.state.chat_stop_operations.len(), 1);
}

#[test]
fn releasing_the_composer_stop_early_sends_nothing_and_shows_the_hold_hint() {
    use crate::state::StopLook;
    use alfonso_core::wire::stop::StopControl;

    let (mut rt, agent, _) = running_composer();
    rt.update(|s, _| *s.windows.first_mut().gate = Gate::settled(crate::gate::now(s)));
    let at = composer_stop(&rt);
    press_and_hold(&mut rt, at);
    pass(&mut rt, 0.5);
    let held = rt
        .state
        .stop_look(crate::state::FIRST, &agent)
        .progress
        .expect("the hold shows its progress");
    assert!((0.2..0.5).contains(&held), "a third of the hold: {held}");
    let_go(&mut rt, at);
    assert!(
        rt.state.chat_stop_operations.is_empty(),
        "releasing early sent a stop"
    );
    assert_eq!(
        rt.state.stop_look(crate::state::FIRST, &agent),
        StopLook {
            control: Some(StopControl::Ready),
            progress: None,
            interrupting: None,
            hint: Some("Hold to stop"),
            failed: None,
            run: rt.state.stop_look(crate::state::FIRST, &agent).run,
        }
    );
    assert!(top_of(&rt, "Hold to stop").is_some(), "the hint is drawn");
    pass(&mut rt, 3.);
    assert!(rt.state.chat_stop_operations.is_empty());
}

/// The hint after an early release goes when the poll lets it go at its
/// time on the window's clock, and not before. The chat is not rebuilt
/// in between.
#[test]
fn the_stop_hint_stays_on_a_kept_chat_until_the_poll_lets_it_go() {
    use alfonso_core::wire::stop::HOLD_HINT;

    let (mut rt, _, _) = running_composer();
    rt.update(|s, _| *s.windows.first_mut().gate = Gate::settled(crate::gate::now(s)));
    let at = composer_stop(&rt);
    press_and_hold(&mut rt, at);
    pass(&mut rt, 1.);
    let_go(&mut rt, at);
    assert!(top_of(&rt, "Hold to stop").is_some(), "the hint is drawn");
    // Let the release settle without advancing the clock.
    rt.frame(0.);
    let pane = rt
        .state
        .shown_panes(crate::state::FIRST)
        .into_iter()
        .find(|(_, component)| component.is_chat())
        .expect("the chat is drawn")
        .0;
    let built = pane_cells::builds_of(pane);
    // One frame short of the hint's time on the window's clock, each frame
    // building the window again as any change elsewhere would.
    let frames = (HOLD_HINT.as_secs_f64() / 0.05).round() as usize - 1;
    for _ in 0..frames {
        rt.invalidate();
        rt.frame(0.05);
    }
    assert!(
        top_of(&rt, "Hold to stop").is_some(),
        "the hint went before its time on the window's clock"
    );
    assert_eq!(
        pane_cells::builds_of(pane),
        built,
        "the chat was built while its hint waited"
    );
    rt.frame(0.1);
    assert!(
        top_of(&rt, "Hold to stop").is_none(),
        "the hint stayed after the poll let it go"
    );
}

/// Stop leaves the message box when a draft puts Send in its place. A hold
/// on it ends with it: a control that is no longer shown stops nothing,
/// whether or not its release is ever seen.
#[test]
fn a_hold_on_stop_ends_when_a_draft_puts_send_in_its_place() {
    let (mut rt, agent, _) = running_composer();
    rt.update(|s, _| *s.windows.first_mut().gate = Gate::settled(crate::gate::now(s)));
    let at = composer_stop(&rt);
    press_and_hold(&mut rt, at);
    pass(&mut rt, 1.);
    assert!(
        rt.state
            .stop_look(crate::state::FIRST, &agent)
            .progress
            .is_some()
    );
    // A quote arrives in the box while the pointer is still down.
    rt.update(|s, _| {
        assert!(
            s.chat_box_mut(crate::state::FIRST, &agent)
                .unwrap()
                .editor
                .draft
                .add("Earlier words")
        );
        s.publish_chat_draft(crate::state::FIRST, &agent);
    });
    rt.frame(0.);
    assert!(rect_of(&rt, "stop").is_none());
    pass(&mut rt, 3.);
    assert!(
        rt.state.chat_stop_operations.is_empty(),
        "a hold outlived its Stop"
    );
    // The pointer comes up where Send now stands. That is no press of Send.
    let_go(&mut rt, at);
    assert!(rt.state.chat_send_operations.is_empty());
    // With the draft gone Stop is back, at rest.
    rt.update(|s, _| {
        s.set_chat_draft(&agent, Default::default());
    });
    rt.frame(0.);
    assert_eq!(
        rt.state.stop_look(crate::state::FIRST, &agent).progress,
        None
    );
    pass(&mut rt, 3.);
    assert!(rt.state.chat_stop_operations.is_empty());
}

/// The same when no release arrives at all. In the test above Rune tells
/// the control that left that its press was cancelled, and that alone ends
/// the hold. The hold must not depend on it, so here it starts without a
/// pointer.
#[test]
fn a_hold_on_stop_ends_with_its_stop_even_if_no_release_arrives() {
    let (mut rt, agent, _) = running_composer();
    rt.update(|s, tx| {
        *s.windows.get_mut(tx.window_key()).gate = Gate::settled(crate::gate::now(s));
        let shown = s.data.chat_at(&agent);
        let run = shown.key.as_ref();
        let run = run.and_then(|key| s.data.chat_stoppable(key));
        s.stop_down(&agent, &shown, run.as_deref(), 1, tx);
    });
    pass(&mut rt, 1.);
    assert!(
        rt.state
            .stop_look(crate::state::FIRST, &agent)
            .progress
            .is_some(),
        "the hold did not start"
    );
    rt.update(|s, _| {
        assert!(
            s.chat_box_mut(crate::state::FIRST, &agent)
                .unwrap()
                .editor
                .draft
                .add("Earlier words")
        );
        s.publish_chat_draft(crate::state::FIRST, &agent);
    });
    pass(&mut rt, 3.);
    assert!(
        rt.state.chat_stop_operations.is_empty(),
        "a hold outlived its Stop"
    );
    rt.update(|s, _| {
        s.set_chat_draft(&agent, Default::default());
    });
    rt.frame(0.);
    assert_eq!(
        rt.state.stop_look(crate::state::FIRST, &agent).progress,
        None
    );
}

#[test]
fn a_script_driven_chat_cannot_stop_its_turn_even_with_a_full_hold() {
    let (mut rt, agent, _) = running_composer();
    rt.update(|s, _| {
        *s.windows.first_mut().gate = Gate::settled(crate::gate::now(s));
        s.windows.first_mut().gate.look_only();
    });
    let at = composer_stop(&rt);
    let ready = rt.state.stop_look(crate::state::FIRST, &agent);
    press_and_hold(&mut rt, at);
    pass(&mut rt, 3.5);
    let_go(&mut rt, at);
    assert!(rt.state.chat_stop_operations.is_empty());
    assert_eq!(rt.state.stop_look(crate::state::FIRST, &agent), ready);
}

#[test]
fn the_composer_buttons_steer_now_or_wait_for_the_turn_through_the_send_gate() {
    let (mut rt, agent, key) = running_composer();
    rt.update(|s, _| {
        *s.windows.first_mut().gate = Gate::settled(crate::gate::now(s));
        s.chat_sends = Some(Vec::new());
    });
    for (words, label, steer) in [
        ("Add this", "Add to this turn", true),
        ("Afterwards", "Send after this turn", false),
    ] {
        rt.update(|s, _| s.chat_draft(crate::state::FIRST, &agent).insert(words));
        rt.frame(0.);
        let button = labelled(&rt, label).unwrap();
        click(&mut rt, button);
        let sent = rt.state.chat_sends.as_ref().unwrap().last().unwrap();
        assert_eq!(sent.text, words);
        assert_eq!(sent.steer, steer);
        assert_eq!(
            rt.state.chat_send_operations.last(),
            Some(&alfonso_core::panes::chat_files::send_operation(
                &key.1,
                words,
                &[]
            ))
        );
    }
    assert_eq!(rt.state.chat_sends.as_ref().unwrap().len(), 2);
}

/// The element that holds the keyboard, by its key.
pub(crate) fn keyboard_at(rt: &Runtime<App>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|element| element.focused && !element.exiting)
        .and_then(|element| element.key)
}

fn press_key(rt: &mut Runtime<App>, key: Key) {
    press_with(rt, key, Mods::default());
}

fn press_with(rt: &mut Runtime<App>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    rt.frame(0.);
}

/// Goes back, or forward, through the window's history with its keys: ⌘[
/// and ⌘] on a Mac, Alt+← and Alt+→ elsewhere.
pub(crate) fn go_in_history(rt: &mut Runtime<App>, forward: bool) {
    let (key, mods) = if cfg!(target_os = "macos") {
        (
            Key::Command(if forward { ']' } else { '[' }),
            Mods {
                cmd: true,
                logo: true,
                ..Mods::default()
            },
        )
    } else {
        (
            if forward { Key::Right } else { Key::Left },
            Mods {
                alt: true,
                ..Mods::default()
            },
        )
    };
    press_with(rt, key, mods);
    settle(rt, 4);
}

pub(crate) fn press_text(rt: &mut Runtime<App>, text: &str) {
    press_key(rt, Key::Text(text.into()));
}

const AFTER_CLICK_WORDS: [&str; 7] = [
    "we expect a limit here",
    "please run",
    "thanks",
    "so what",
    "quick question",
    "1 thing",
    "Capital letters work.",
];

fn type_without_a_frame(rt: &mut Runtime<App>, text: &str) {
    for ch in text.chars() {
        rt.key(KeyEvent {
            key: Key::Text(ch.to_string()),
            mods: Mods {
                shift: ch.is_uppercase(),
                ..Mods::default()
            },
        });
    }
    settle(rt, 3);
}

fn focused_editor(rt: &Runtime<App>, key: &str) -> bool {
    rt.elements()
        .iter()
        .any(|e| e.focused && e.edit_range.is_some() && e.path.contains(key))
}

const REVERSE_TAB: Mods = Mods {
    shift: true,
    alt: false,
    cmd: false,
    ctrl: false,
    logo: false,
};

/// ⌥⌘ on a Mac, Ctrl+Alt elsewhere: with ↑ or ↓, the rail's previous or
/// next Alfonso.
pub(crate) const RAIL_STEP: Mods = Mods {
    alt: true,
    cmd: true,
    ctrl: !cfg!(target_os = "macos"),
    logo: cfg!(target_os = "macos"),
    shift: false,
};

pub(crate) fn focus_message_box(rt: &mut Runtime<App>) -> String {
    let agent = rt
        .state
        .current_agent(crate::state::FIRST)
        .expect("the Focus group")
        .to_owned();
    let name = &rt.state.agent(&agent).unwrap().name;
    let field = labelled(rt, &format!("Message {name}")).expect("the message box");
    click(rt, field);
    assert!(rt.elements().iter().any(|e| e.focused && e.caret.is_some()));
    agent
}

#[test]
fn tab_steps_only_through_panes_and_wraps_at_both_ends() {
    let mut rt = window_of((1400., 820.));
    assert_eq!(keyboard_at(&rt), None, "startup gives no pane focus");
    // Notes (pane 9) sits above the Context tabs in the right column, so it
    // comes between the chat and Context in the order of the page.
    for pane in [1, 2, 3, 4, 9, 5, 6, 7, 8, 1] {
        press_key(&mut rt, Key::Tab);
        assert_eq!(keyboard_at(&rt), Some(pane_key(pane)));
    }
    for pane in [8, 7, 6, 5, 9, 4, 3, 2, 1, 8] {
        press_with(&mut rt, Key::Tab, REVERSE_TAB);
        assert_eq!(keyboard_at(&rt), Some(pane_key(pane)));
    }
    rt.update(|_, tx| tx.blur());
    rt.frame(0.);
    assert_eq!(keyboard_at(&rt), None);
    press_with(&mut rt, Key::Tab, REVERSE_TAB);
    assert_eq!(keyboard_at(&rt), Some(pane_key(8)));
}

#[test]
fn tab_skips_chrome_but_accessibility_can_focus_and_press_it() {
    use rune::accesskit::Action;
    let mut rt = window_of((1400., 820.));
    assert!(rt.accessibility_action("view-Transcripts", Action::Focus, None));
    rt.frame(0.);
    assert_eq!(keyboard_at(&rt).as_deref(), Some("view-Transcripts"));
    press_text(&mut rt, "]");
    assert_eq!(
        rt.state.view_of(crate::state::FIRST).title(),
        "Focus",
        "a page tab is not a pane"
    );
    press_key(&mut rt, Key::Tab);
    assert_eq!(keyboard_at(&rt), Some(pane_key(1)));
    assert!(rt.accessibility_action("view-Transcripts", Action::Click, None));
    rt.frame(0.);
    assert_eq!(rt.state.view_of(crate::state::FIRST).title(), "Chats");
    assert_eq!(keyboard_at(&rt), None);

    let rail = format!("rail-{}", crate::rail::order(&rt.state.model, None)[1].id);
    assert!(rt.accessibility_action(&rail, Action::Click, None));
    rt.frame(0.);
    assert_eq!(format!("rail-{}", *rt.state.windows.first().focus), rail);
    assert!(rt.accessibility_action("asks", Action::Click, None));
    rt.frame(0.);
    assert_eq!(rt.state.view_of(crate::state::FIRST).title(), "Asks");
}

#[test]
fn tab_in_a_message_box_keeps_the_draft_caret_and_pane() {
    let mut rt = window_of((1400., 820.));
    let agent = focus_message_box(&mut rt);
    press_text(&mut rt, "A draft to keep");
    let caret = |rt: &Runtime<App>| rt.elements().iter().find_map(|e| e.edit_range);
    let keyboard = keyboard_at(&rt);
    let selection = caret(&rt).expect("the message box has a caret");
    for mods in [Mods::default(), REVERSE_TAB] {
        press_with(&mut rt, Key::Tab, mods);
        assert_eq!(keyboard_at(&rt), keyboard);
        assert_eq!(caret(&rt), Some(selection));
        assert_eq!(
            rt.state.composer(&agent).unwrap().draft.text,
            "A draft to keep"
        );
        assert_eq!(*rt.state.windows.first().focused_pane, Some(4));
    }
}

#[test]
fn pane_letters_fill_the_view_and_a_match_gives_its_pane_the_keyboard() {
    let mut rt = window_of((1400., 820.));
    press_text(&mut rt, "g");
    let elements = rt.elements();
    for (pane, letter) in [1, 2, 3, 4, 9, 5, 6, 7, 8]
        .into_iter()
        .zip(["a", "s", "d", "f", "q", "w", "e", "r", "t"])
    {
        let key = format!("pane-letter-{pane}");
        let at = elements
            .iter()
            .position(|e| e.key.as_deref() == Some(&key))
            .unwrap();
        assert!(
            elements
                .iter()
                .any(|e| e.parent == Some(at) && e.text.as_deref() == Some(letter))
        );
    }
    assert!(top_of(&rt, "Pick a pane").is_some());
    assert!(top_of(&rt, "Cancel").is_some());
    assert!(top_of(&rt, "Next pane").is_none());
    press_text(&mut rt, "e");
    assert_eq!(keyboard_at(&rt), Some(pane_key(6)));
    assert!(rect_of(&rt, "pane-letter-6").is_none());
    assert!(top_of(&rt, "Next pane").is_some());
}

#[test]
fn an_unmatched_key_dismisses_pane_letters_without_reaching_the_pane() {
    let mut rt = window_of((1400., 820.));
    let board = pane_key(2);
    let border = |rt: &Runtime<App>| {
        let elements = rt.elements();
        elements
            .iter()
            .filter_map(|e| {
                let key = e.key.as_deref()?;
                key.starts_with("board-2-lane-")
                    .then(|| (key.to_owned(), elements[e.parent.unwrap()].border_color))
            })
            .collect::<Vec<_>>()
    };
    rt.update(|_, tx| tx.focus(pane_key(2), false));
    rt.frame(0.);
    let before = border(&rt);
    assert!(!before.is_empty(), "the board shows lanes");
    for key in [Key::Escape, Key::Down] {
        press_text(&mut rt, "g");
        press_key(&mut rt, key);
        assert_eq!(keyboard_at(&rt), Some(board.clone()));
        assert!(rect_of(&rt, "pane-letter-2").is_none());
        assert_eq!(border(&rt), before);
    }
    press_key(&mut rt, Key::Down);
    assert_ne!(border(&rt), before, "the board normally takes Down");
}

#[test]
fn brackets_step_and_wrap_through_pages_and_enter_from_a_place() {
    // Tall enough for every place to stand on the rail; in a shorter window
    // the last ones, Settings among them, fold into More, which these tests
    // aren't about.
    let mut rt = window_of((1400., 1080.));
    rt.update(|s, _| {
        s.show_page("Fleet");
        crate::pages::scene_add(s, "Blank");
        s.show_page("Focus");
    });
    rt.frame(0.);
    press_key(&mut rt, Key::Tab);
    assert_eq!(keyboard_at(&rt), Some(pane_key(1)));
    for (key, title) in [
        ("]", "Chats"),
        ("]", "Fleet"),
        ("]", "Blank"),
        ("]", "Focus"),
        ("[", "Blank"),
        ("[", "Fleet"),
        ("[", "Chats"),
        ("[", "Focus"),
    ] {
        press_text(&mut rt, key);
        assert_eq!(rt.state.view_of(crate::state::FIRST).title(), title);
        assert_eq!(keyboard_at(&rt), None, "the window has focus on {title}");
    }
    for (key, title) in [("]", "Focus"), ("[", "Blank")] {
        let rooms = rect_of(&rt, "place-Rooms").unwrap();
        click(&mut rt, rooms);
        assert_eq!(rt.state.view_of(crate::state::FIRST).title(), "Rooms");
        assert_eq!(keyboard_at(&rt), None);
        press_text(&mut rt, key);
        assert_eq!(rt.state.view_of(crate::state::FIRST).title(), title);
    }
    press_key(&mut rt, Key::Tab);
    assert!(keyboard_at(&rt).is_some());
    let settings = rect_of(&rt, "open-settings").unwrap();
    click(&mut rt, settings);
    assert_eq!(rt.state.view_of(crate::state::FIRST).title(), "Settings");
    assert_eq!(keyboard_at(&rt), Some(pane_key(1)), "Settings takes focus");
}

#[test]
fn modified_arrows_step_and_wrap_on_the_rail_even_inside_a_message_box() {
    let mut rt = window_of((1400., 820.));
    let order: Vec<_> = crate::rail::order(&rt.state.model, None)
        .into_iter()
        .map(|a| a.id.clone())
        .collect();
    let first = &order[0];
    let last = order.last().unwrap();
    assert_eq!(&*rt.state.windows.first().focus, first);
    press_with(&mut rt, Key::Down, RAIL_STEP);
    assert_eq!(*rt.state.windows.first().focus, order[1]);
    press_with(&mut rt, Key::Up, RAIL_STEP);
    assert_eq!(&*rt.state.windows.first().focus, first);
    assert_eq!(&focus_message_box(&mut rt), first);
    press_text(&mut rt, "Unsent");
    press_with(&mut rt, Key::Up, RAIL_STEP);
    assert_eq!(
        &*rt.state.windows.first().focus,
        last,
        "wrap back worked while typing"
    );
    assert_eq!(rt.state.composer(first).unwrap().draft.text, "Unsent");
    press_with(&mut rt, Key::Down, RAIL_STEP);
    assert_eq!(
        &*rt.state.windows.first().focus,
        first,
        "forward wraps to the first row"
    );
    assert_eq!(&focus_message_box(&mut rt), first);
    press_with(&mut rt, Key::Down, RAIL_STEP);
    assert_eq!(
        *rt.state.windows.first().focus,
        order[1],
        "forward worked while typing"
    );
    assert_eq!(focus_message_box(&mut rt), order[1]);
    press_with(&mut rt, Key::Up, RAIL_STEP);
    assert_eq!(
        &*rt.state.windows.first().focus,
        first,
        "back worked while typing"
    );
}

#[test]
fn rail_keys_step_from_the_group_whose_message_box_holds_focus() {
    use crate::views::{Axis, Child, Component, Extent, Node};
    let mut rt = window_of((1400., 820.));
    let order: Vec<_> = crate::rail::order(&rt.state.model, None)
        .into_iter()
        .map(|a| a.id.clone())
        .collect();
    let (first, second) = (order[0].clone(), order[1].clone());
    let group = |id, agent| Child {
        size: Extent::Fr(1.),
        node: Node::Group {
            id,
            agent,
            root: Box::new(Node::Pane {
                id: id + 10,
                component: Component::Chat,
                tabs: Vec::new(),
                chat_detail: None,
            }),
        },
    };
    rt.update(|s, _| {
        s.set_shown_root(Node::Split {
            axis: Axis::Row,
            children: vec![group(1, first.clone()), group(2, second.clone())],
        });
    });
    rt.frame(0.);
    let name = &rt.state.agent(&second).unwrap().name;
    let field = labelled(&rt, &format!("Message {name}")).expect("the second group's box");
    click(&mut rt, field);
    press_with(&mut rt, Key::Up, RAIL_STEP);
    assert_eq!(*rt.state.windows.first().focus, first);
    assert_eq!(keyboard_at(&rt), Some(pane_key(11)));
}

#[test]
fn t_cycles_a_tabbed_pane_and_does_not_change_an_untabbed_pane() {
    use crate::views::Component::*;
    let mut rt = window_of((1400., 820.));
    let showing = |rt: &Runtime<App>| {
        rt.state
            .view_of(crate::state::FIRST)
            .root
            .pane_tabs(4)
            .unwrap()
            .0
    };
    press_text(&mut rt, "t");
    assert_eq!(showing(&rt), Chat, "the window itself has no tabs to step");
    press_key(&mut rt, Key::Tab);
    press_text(&mut rt, "t");
    assert_eq!(keyboard_at(&rt), Some(pane_key(1)));
    assert_eq!(showing(&rt), Chat);

    press_text(&mut rt, "g");
    press_text(&mut rt, "f");
    for tab in [Artifacts, Work, ContextMap, Chat] {
        press_text(&mut rt, "t");
        assert_eq!(keyboard_at(&rt), Some(pane_key(4)));
        assert_eq!(showing(&rt), tab);
    }
}

#[test]
fn in_a_narrow_pane_the_tab_showing_keeps_its_whole_name() {
    let width = |rt: &Runtime<App>, tab: &str| {
        rect_of(rt, &format!("tab-4-{tab}")).expect("the tab is drawn")[2]
    };
    // The same pane with room for every name, to measure against. Chat is
    // the tab to test with: its header also holds the detail control, so at
    // this width the names don't all fit. Under another tab that control is
    // gone and they do.
    let wide = window_of((1728., 1080.));
    let narrow = window_of((900., 700.));
    assert!(
        (width(&narrow, "chat") - width(&wide, "chat")).abs() < 0.5,
        "Chat is showing and is cut to {} of {} points",
        width(&narrow, "chat"),
        width(&wide, "chat")
    );
    assert!(
        width(&narrow, "artifacts") < width(&wide, "artifacts") - 0.5,
        "the pane has room for every name, so this proves nothing"
    );
}

#[test]
fn a_dialog_keeps_tab_and_other_keys_off_the_window() {
    let mut rt = window_of((1400., 820.));
    press_text(&mut rt, "g");
    press_text(&mut rt, "f");
    rt.update(|s, _| {
        let agent = s.windows.first().focus.clone();
        let opens = crate::chat::items::Opens {
            ask: "sample-ask".into(),
            outcome: "answered".into(),
            answer: Some("Yes".into()),
            closed_at: 0,
        };
        crate::panes::ask_dialog::open_from_chat(
            s,
            crate::dialog::one_holder::By::Itself(s.windows.first_id()),
            &agent,
            &opens,
            "A sample ask",
        );
    });
    rt.frame(0.);
    assert!(rt.state.windows.first().dialog.is_some());
    let agent = rt.state.windows.first().focus.clone();
    let panes = rt.state.view_of(crate::state::FIRST).root.panes();
    for (key, mods) in [
        (Key::Tab, Mods::default()),
        (Key::Tab, REVERSE_TAB),
        (Key::Text("g".into()), Mods::default()),
        (Key::Text("a".into()), Mods::default()),
        (Key::Text("[".into()), Mods::default()),
        (Key::Text("]".into()), Mods::default()),
        (Key::Text("t".into()), Mods::default()),
        (Key::Up, RAIL_STEP),
        (Key::Down, RAIL_STEP),
    ] {
        press_with(&mut rt, key, mods);
        assert!(rt.state.windows.first().dialog.is_some());
        assert_eq!(rt.state.view_of(crate::state::FIRST).title(), "Focus");
        assert_eq!(*rt.state.windows.first().focus, agent);
        assert_eq!(rt.state.view_of(crate::state::FIRST).root.panes(), panes);
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.focused && e.path.contains(crate::dialog::SURFACE))
        );
        assert!(!*rt.state.windows.first().pane_letters);
    }
    press_key(&mut rt, Key::Escape);
    assert!(rt.state.windows.first().dialog.is_none());
    assert_eq!(keyboard_at(&rt), Some(pane_key(4)));
}

#[test]
fn navigation_characters_typed_in_a_message_box_stay_text() {
    let mut rt = window_of((1400., 820.));
    let agent = focus_message_box(&mut rt);
    let keyboard = keyboard_at(&rt);
    let mut expected = String::new();
    for key in ["g", "a", "[", "]", "t"] {
        press_text(&mut rt, key);
        expected.push_str(key);
        assert_eq!(
            rt.state.composer(&agent).unwrap().draft.text,
            expected,
            "{key} must be typed"
        );
        assert_eq!(keyboard_at(&rt), keyboard);
        assert_eq!(rt.state.view_of(crate::state::FIRST).title(), "Focus");
        assert!(!*rt.state.windows.first().pane_letters);
        assert_eq!(
            rt.state
                .view_of(crate::state::FIRST)
                .root
                .pane_tabs(4)
                .unwrap()
                .0,
            crate::views::Component::Chat
        );
    }
}

#[test]
fn a_writing_chat_offers_the_fleet_in_rail_order_and_return_only_picks() {
    let mut rt = window_of((1400., 820.));
    rt.update(|s, _| {
        *s.windows.first_mut().gate = Gate::settled(crate::gate::now(s));
        for (index, agent) in s.model.agents.iter_mut().enumerate() {
            agent.name = format!("Juniper-{index}");
        }
    });
    settle(&mut rt, 2);
    let agent = focus_message_box(&mut rt);
    let ordered: Vec<_> = crate::rail::order(&rt.state.model, None)
        .into_iter()
        .map(|agent| agent.name.clone())
        .collect();
    press_text(&mut rt, "@j");
    settle(&mut rt, 2);
    assert!(top_of(&rt, "FONSOS").is_some());
    let offered: Vec<_> = rt
        .elements()
        .into_iter()
        .filter(|element| {
            element
                .key
                .as_deref()
                .is_some_and(|key| key.starts_with("mention-name-"))
        })
        .map(|element| {
            element
                .label
                .unwrap()
                .split(',')
                .next()
                .unwrap()
                .to_string()
        })
        .collect();
    assert_eq!(offered, ordered);
    press_return(&mut rt, false);
    settle(&mut rt, 2);
    assert!(
        rt.state.data.outbox.sent.is_empty(),
        "picking a name sent a chat message"
    );
    assert_eq!(
        rt.state.composer(&agent).unwrap().draft.text,
        format!("@{} ", ordered[0])
    );
    assert!(rect_of(&rt, "mention-list").is_none());
}

// A mistyped name must not turn the Enter meant to pick it into a send.
#[test]
fn a_mention_no_name_matches_keeps_the_list_and_return_sends_nothing() {
    let mut rt = window_of((1400., 820.));
    rt.update(|s, _| *s.windows.first_mut().gate = Gate::settled(crate::gate::now(s)));
    let agent = focus_message_box(&mut rt);
    press_text(&mut rt, "@zzqx");
    settle(&mut rt, 2);
    assert!(rect_of(&rt, "mention-list").is_some());
    assert!(top_of(&rt, "No name starts with \u{201c}zzqx\u{201d}.").is_some());
    assert!(top_of(&rt, "FONSOS").is_none());
    // Twice: the first Return must not put the list away for the second.
    for _ in 0..2 {
        physical_return(&mut rt);
        settle(&mut rt, 2);
        assert!(
            rt.state.data.outbox.sent.is_empty(),
            "Return on a name nobody has sent the message"
        );
        assert_eq!(rt.state.composer(&agent).unwrap().draft.text, "@zzqx");
        assert!(rect_of(&rt, "mention-list").is_some());
    }
    // Correcting the name brings the names back.
    for _ in 0..4 {
        press_key(&mut rt, Key::Backspace);
    }
    settle(&mut rt, 2);
    assert!(top_of(&rt, "FONSOS").is_some());
    press_text(&mut rt, "zzqx");
    settle(&mut rt, 2);
    assert!(rect_of(&rt, "mention-none").is_some());
    // Esc puts the list away, and the words can then be sent as written.
    press_key(&mut rt, Key::Escape);
    settle(&mut rt, 2);
    assert!(rect_of(&rt, "mention-list").is_none());
    physical_return(&mut rt);
    settle(&mut rt, 2);
    assert_eq!(rt.state.data.outbox.sent.len(), 1);
}

#[test]
fn a_run_chat_that_writes_to_nobody_never_opens_the_names() {
    let reader = pane_key(crate::dialog::run_transcript::PANE);
    let mut rt = window();
    rt.update(|s, _| crate::panes::analytics::runs_scenes::transcript(s));
    settle(&mut rt, 4);
    let focus = reader.clone();
    rt.update(move |_, tx| tx.focus(focus.clone(), false));
    settle(&mut rt, 2);
    assert_eq!(keyboard_at(&rt), Some(reader));
    assert!(
        rect_of(&rt, "prompt-words").is_none(),
        "a read-only chat has no box"
    );
    press_text(&mut rt, "@");
    settle(&mut rt, 2);
    assert!(rect_of(&rt, "mention-list").is_none());
    assert!(rt.state.data.outbox.sent.is_empty());
}

#[test]
fn a_chat_send_button_is_pressable_with_the_names_open() {
    let mut rt = window_of((1400., 820.));
    rt.update(|s, _| *s.windows.first_mut().gate = Gate::settled(crate::gate::now(s)));
    let id = focus_message_box(&mut rt);
    press_text(&mut rt, "@");
    settle(&mut rt, 2);
    assert!(rect_of(&rt, "mention-list").is_some());
    let send = rect_of(&rt, "send").unwrap();
    click(&mut rt, send);
    settle(&mut rt, 2);
    assert_eq!(rt.state.data.outbox.sent.len(), 1);
    assert!(rt.state.composer(&id).unwrap().draft.text.is_empty());
    assert!(rect_of(&rt, "mention-list").is_none());
}

// The keyboard must be able to leave the message box, or nothing but
// writing can be done without the mouse. Esc hands it to the pane and keeps
// what is written; Return on the pane goes back into the box and sends
// nothing.
#[test]
fn escape_leaves_the_message_box_and_return_goes_back() {
    let mut rt = window();
    let agent = crate::rail::order(&rt.state.model, None)[0].id.clone();
    let name = rt.state.agent(&agent).expect("a Fonso").name.clone();
    let id = agent.clone();
    rt.update(move |s, _| s.show_alone(id));
    rt.update(|s, _| *s.windows.first_mut().gate = Gate::settled(crate::gate::now(s)));
    settle(&mut rt, 2);
    let (pane, _) = rt
        .state
        .view_of(crate::state::FIRST)
        .root
        .panes()
        .into_iter()
        .next()
        .expect("the chat's pane");
    let draft = |rt: &Runtime<App>| rt.state.composer(&agent).unwrap().draft.text.clone();

    let message_box = labelled(&rt, &format!("Message {name}")).expect("the message box");
    click(&mut rt, message_box);
    let id = agent.clone();
    rt.update(move |s, _| {
        s.chat_draft(crate::state::FIRST, &id)
            .insert("Half a thought")
    });
    settle(&mut rt, 2);
    assert_ne!(
        keyboard_at(&rt),
        Some(crate::holder::pane_key(pane)),
        "the click put the keyboard in the box"
    );

    press_key(&mut rt, Key::Escape);
    assert_eq!(
        keyboard_at(&rt),
        Some(crate::holder::pane_key(pane)),
        "Esc left the keyboard in the message box"
    );
    assert_eq!(draft(&rt), "Half a thought", "Esc changed what was written");

    press_key(&mut rt, Key::Enter);
    assert_ne!(
        keyboard_at(&rt),
        Some(crate::holder::pane_key(pane)),
        "Return on the pane didn't go back into the box"
    );
    assert_eq!(draft(&rt), "Half a thought");
    assert_eq!(
        rt.state.data.outbox.sent.len(),
        0,
        "going back into the box sent the message"
    );
}
