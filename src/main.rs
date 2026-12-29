//! Starts Alfonso's window, chooses live or sample data, and assembles the
//! frame and the panes for the selected page. The entry point also handles
//! the command-line options for recorded scenes and scripted runs.
//!
//! `README.md` beside `Cargo.toml` says how to build and run it. The code, in
//! the order worth reading:
//! - `state.rs`: window state, its settings and its update loop.
//! - this file: the root view, the app-wide keys, the scenes, and `main`.
//! - `shell.rs`: title bar, rail, status bar. `shell_kit.rs`: the first two
//!   again, drawn with Rune kit's own parts, for comparison.
//! - `theme.rs`: Rune kit in this app's colours.
//! - `holder.rs`: a view's splits, groups and panes, and the gaps to drag.
//! - `views.rs` and `pages.rs`: saved layouts and page commands.
//! - `panes/`, `chat/` and `dialog.rs`: pane content, chats and modal surfaces.
//! - `source.rs`: the live connection and the data it provides.
//! - `placement.rs`: restores and saves window geometry.
//! - `rail.rs`: which Alfonsos the rail lists, in what order.
//! - `creatures.rs`: each Alfonso's creature as a picture.
//! - `palette.rs`: the colour roles, from a theme's tokens.
//! - `ui.rs`: small shared parts. `icons.rs`: the icons, a written file.

// On Windows a program is a console program unless it says otherwise, and
// Windows opens a console window beside every console program started from
// Explorer or by the launcher. The shipped app is a window program. A debug
// build and the tests stay console programs, so their output shows in a
// terminal. A release build's `--scene` and `--snap` runs still write to a
// file or a pipe they are given, as the build jobs do; started by hand in a
// terminal on Windows they print nothing there.
#![cfg_attr(
    all(windows, not(debug_assertions), not(test)),
    windows_subsystem = "windows"
)]
// The areas of tests that a run leaves out are the only users of some helpers.
// A build with every test still says which of them nothing uses.
#![cfg_attr(some_tests, allow(unused_imports, dead_code))]

// Named so that the linker takes its functions into the program.
#[cfg(target_os = "linux")]
use alfonso_older_glibc as _;

mod analytics_scenes;
mod approvals_panel;
mod approvals_under_way;
mod artifact_scenes;
mod brain;
mod changes;
mod chat;
#[cfg(feature = "chat-probe")]
#[path = "../examples/chat_list_probe/run.rs"]
mod chat_list_probe;
mod composer_mentions;
mod creatures;
#[cfg(any(target_os = "windows", target_os = "linux"))]
mod desktop_icon;
mod dialog;
#[cfg(target_os = "macos")]
mod dock_icon;
mod drafts;
mod fed_log;
mod fonts;
mod frame_log;
mod gate;
mod hang_watch;
mod holder;
mod icons;
mod instance;
mod layout_mode;
#[cfg(any(target_os = "linux", test))]
mod linux_startup;
mod magic_context;
mod menu;
mod microphones;
mod module_health;
mod notices_panel;
mod notifications;
mod pages;
mod palette;
mod panes;
mod permission_card;
mod pictures;
mod place_write_scenes;
mod placement;
#[cfg(any(feature = "tooling", test))]
mod poll_log;
mod presence;
mod provider_marks;
mod quote_box;
mod rail;
mod rail_scenes;
mod reference_scenes;
mod room_scenes;
mod snapshot_writer;
use room_scenes::*;
#[cfg(feature = "tooling")]
mod scene_appearance;
mod scene_clock;
mod scene_table;
#[cfg(test)]
mod wall_clock_sites;
use alfonso_core::{window_keys, wire::asks::Refused};
#[cfg(test)]
mod screen_tests;
mod shared_clock;
mod shared_room_scenes;
mod shell;
mod shell_kit;
mod shown;
#[cfg(test)]
mod shown_fields;
mod source;
mod source_syntax;
mod state;
mod stored_pictures;
mod system_passkey;
mod theme;
mod title_panel;
mod tls;
mod ui;
mod unbuilt_keys;
mod unfinished;
mod views;
mod voice;
mod window_scenes;
mod windows;

use rune::{AppSpec, Cx, El, Key, KeyEvent, MacWindowOptions, Mods, Titlebar, Tx, col, row};

use chat::levels::Level;
use panes::step_log::scene::live_step_log_scene;
use rail_scenes::{RailDndScene, context_rail, rail_dnd_scene};
use state::{App, Frame, Options};
use views::{Component, Reach};
pub(crate) use window_scenes::*;

/// The whole window. Rune calls this again after every handler that changed
/// the state and works out what moved; nothing here keeps anything between
/// calls. Each window draws its own page, dialogs and picks: the key Rune
/// draws it with names it among the app's windows.
pub fn view(s: &App, cx: &mut Cx<App>) -> El {
    // A main window that closed while another stayed open is kept hidden
    // and is no longer registered; it has nothing of its own to draw.
    let Some(window) = s.windows.id(cx.window_key()) else {
        return rune::el();
    };
    if *s.first_appearance {
        let dark = cx.system_dark();
        return rune::el()
            .key("initial-appearance")
            .on_mount(move |s: &mut App, tx| s.start_appearance(dark, tx));
    }
    let s = &state::InWindow::new(s, window);
    s.saw_creature_scale(window, cx.env().scale);
    // Without a graphics card, the processor draws every frame of a turning
    // ring, at the size of the whole screen. In a virtual machine that took
    // three of four cores for as long as a Fonso worked, and CortexKit's
    // service didn't answer in time any more. So nothing moves there.
    let by_processor = cx.render_tier().is_some_and(rune::RenderTier::is_software);
    if by_processor {
        cx.reduced_motion(true);
    }
    // The status page's brain turns at once when the system asks for less
    // motion; only a draw can ask Rune for that setting.
    panes::status_page::saw_reduced_motion(s, by_processor || cx.system_reduced_motion());
    // AppKit fixes the timing of native tooltips. Use Rune's system look so
    // chart tooltips can have the same timing on every platform.
    cx.help_look(rune::HelpLook::system(s.palette.sheet_is_dark()));
    // The pointer turns to the hand over everything a press acts on: Rune
    // gives it to every element with a press handler that names no cursor
    // of its own, and keeps the arrow on a disabled one, so no control has
    // to remember to ask for it. While a context menu is open the default
    // is off: Rune's menu rows have no cursor of their own and would take
    // the hand, where the system's own menus keep the arrow. Nothing else
    // can be pointed at then, because the menu lays a press-catcher over
    // the rest of the window, which would take the hand too.
    if s.window().menu.is_none() {
        cx.press_cursor(rune::Cursor::Pointer);
    }
    // Return presses the control the keyboard is on, as Space does, on every
    // system. Rune's own rule is AppKit's, where only Space presses it. A
    // text field and a pane or dialog that takes Return itself still do.
    cx.press_on_return();
    // The setup program's window is the welcome and setup, never what
    // follows here for the regular app.
    if s.run().is_setup() {
        cx.focus_ring(2., 1., s.palette.control_ring);
        let mut layer = Vec::new();
        if let Some(whole) = dialog::setup::program::window(s, cx, &mut layer) {
            return root(s, whole, layer);
        }
    }
    // A named scene can show this test sheet; the app's controls never open it.
    if let Some(sheet) = creatures::scenes::sheet(s) {
        return sheet;
    }
    // The card beside System Settings has a window of its own; only a named
    // scene draws it here, for a picture.
    if let Some(card) = permission_card::drawn_in(s, cx) {
        return card;
    }
    // A named scene can show a Getting started page as the whole window;
    // the app's controls never open one.
    #[cfg(any(feature = "tooling", test))]
    if let Some(page) = dialog::setup::getting_started_scenes::draw(s, cx) {
        return root(s, page, Vec::new());
    }
    s.window().native_pages.begin_draw();
    // The ring a control shows when the keyboard, not the pointer, moved
    // the focus to it.
    cx.focus_ring(2., 1., s.palette.control_ring);
    // What draws over the body: a dragged tab, notices and open dialogs.
    // It is mounted after the body, so it escapes whatever would clip it
    // where it is declared.
    let mut layer = Vec::new();
    // Rune applies daemon replies before it handles presses and keys. The
    // keyed element mounts after both, so it can record the place before
    // drawing without waking an idle window.
    layer.push(
        rune::el()
            .key(s.history_observer_key(window))
            .absolute(0., 0.)
            .size(0., 0.)
            .a11y_hidden()
            .on_mount(App::observe_history),
    );
    // Where nothing in the frame below could work, one page is the whole
    // window: the welcome, or the setup it opened, where CortexKit isn't set
    // up, and a page for each other reason (`module_health::page`).
    if let Some(whole) = module_health::welcome::window(s, cx, &mut layer) {
        s.window().native_pages.end_draw();
        return root(s, whole, layer);
    }
    let (title_bar, rail) = match *s.frame {
        Frame::Own => (shell::title_bar(s, cx), shell::rail(s, cx)),
        Frame::Kit => (
            shell_kit::title_bar(s, cx, &mut layer),
            shell_kit::rail(s, cx),
        ),
    };
    let body = col()
        .w_full()
        .h_full()
        .fill(s.palette.paper)
        .on_key_preview(preview_key)
        .on_key_up(panes::release_key)
        // The body fills the window, so its place on the screen is the
        // window's: the input gate is told when that changes.
        .on_screen_layout(move |s: &mut App, rect| gate::placed(s, window, rect))
        .child(title_bar)
        // `min_h(0.0)`: a flex child is never smaller than its content
        // unless told so, and the rail's list can be taller than the window.
        .child(
            row().w_full().grow(1.).min_h(0.).child(rail).child(
                module_health::replacement(s)
                    .or_else(|| rail::quick_area::view(s, cx))
                    .or_else(|| panes::start::view(s))
                    .map_or_else(
                        || holder::view(s),
                        |replaced| {
                            // No pane is drawn, so none wants a picture read.
                            chat::files::keep_drawn(s, window, None);
                            replaced
                        },
                    ),
            ),
        )
        .child(shell::status_bar(s));
    let body = if s.window().status_scene_focus.is_some() {
        body.on_layout_tx(|s: &mut App, _, tx| {
            if let Some(pane) = s.windows.get_mut(tx.window_key()).status_scene_focus.take() {
                // A picture shows the window as the keyboard leaves it, so
                // the pane it focuses shows the ring on its picked row.
                tx.focus(holder::pane_key(pane), true);
            }
        })
    } else {
        body
    };
    holder::draw_drag(s, &mut layer);
    chat::slash::draw(s, window, cx, &mut layer);
    composer_mentions::draw(s, window, cx, &mut layer);
    notices_panel::draw(s, cx, &mut layer);
    approvals_panel::draw(s, window, cx, &mut layer);
    rail::split::draw_panel(s, cx, &mut layer);
    rail::panel::draw(s, cx, &mut layer);
    pages::draw_notice(s, window, &mut layer);
    chat::detail::draw(s, window, &mut layer);
    panes::analytics::range::draw(s, window, cx, &mut layer);
    panes::analytics::runs::draw_about(s, window, &mut layer);
    panes::analytics::runs_filters::draw(s, window, &mut layer);
    magic_context::draw_projects(s, window, cx, &mut layer);
    dialog::draw(s, cx, &mut layer);
    ui::picker::draw(s, window, cx, &mut layer);
    panes::step_log::preview::draw(s, window, cx, &mut layer);
    magic_context::notes::preview::draw(s, window, cx, &mut layer);
    panes::settings::draw_reset_card(s, window, cx, &mut layer);
    menu::draw(s, window, &mut layer);
    s.window().native_pages.end_draw();
    root(s, body, layer)
}

/// Rune slides layout changes and fades elements in and out after input
/// by default. Keeping the body and every overlay under this one root makes
/// those changes land at once across the window; hover and selection
/// colours still ease. The root also gives every selectable text beneath it
/// the app's selection colour, so none falls back to Rune's faint default.
fn root(s: &state::InWindow, body: El, layer: Vec<El>) -> El {
    let root = history_mouse(
        rune_kit::root(body, layer)
            .selection_color_within(s.palette.text_selection)
            .instant_changes()
            // Any press, wherever it lands, hides the keyboard's rings.
            .on_any_press(|s: &mut App, _, _, tx| {
                s.pointer_leads(tx.window_key(), true);
                s.clicked(tx.window_key(), true);
            }),
    );
    // Forced help wins over every other tooltip. Listen for just the first
    // pointer move after an arrow key reaches a timed card, even outside chat.
    if s.window().chat_time_by_key.is_some() {
        root.on_pointer_move_local(|s: &mut App, _, tx| {
            if let Some(window) = s.windows.live_mut(tx.window_key())
                && window.chat_time_by_key.is_some()
            {
                *window.chat_time_by_key = None;
            }
        })
    } else {
        root
    }
}

/// Keys no focused control took. `Key::Command` is the platform's shortcut
/// key with a character: Command on macOS, Ctrl elsewhere.
fn on_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // Otherwise Rune would copy selected reading text after the app passes on the key.
    if s.windows.get(tx.window_key()).gate.looks_only()
        && ev.mods.cmd
        && ev.edit_command() == Some('c')
    {
        return true;
    }
    log_chord("window", ev, tx);
    if s.run().is_setup() {
        return dialog::setup::program::key(s, ev, tx);
    }
    // A page stands in place of the frame, whose keys do nothing there; a
    // dialog over it holds the keyboard as over the frame, and one the page
    // hides doesn't.
    if module_health::welcome::covers(s, tx.window_key()) {
        return (s.windows.get(tx.window_key()).dialog.is_none()
            || module_health::hides_dialog(s, tx))
            && (module_health::welcome::key(s, ev, tx) || windows::close_key(s, ev, tx));
    }
    // With nothing focused, no earlier handler saw an Escape meant for the
    // explanation over a chat's model line.
    if chat::fallback::escape_key(s, ev, tx) {
        return true;
    }
    if rail::quick_area::key(s, ev, tx) || history_key(s, ev, tx) {
        return true;
    }
    // A dialog over the window holds the keyboard: the window's own keys
    // wait until it closes.
    if s.windows.get(tx.window_key()).dialog.is_some()
        || s.windows.get(tx.window_key()).menu.is_some()
        || rail::panel::holds_keys(s, tx.window_key())
    {
        return false;
    }
    if windows::close_key(s, ev, tx) {
        return true;
    }
    // When nothing has focus, no focused control passes the key through the
    // window's earlier handler.
    if tx.focused().is_none() && window_key(s, ev, tx) {
        return true;
    }
    if panes::start::shows(s, tx.window_key()).is_none() && layout_mode::fallback_key(s, ev, tx) {
        return true;
    }
    if command_shortcut(s, ev, tx) {
        return true;
    }
    // The Nth Alfonso on the rail.
    if let Some(digit @ '1'..='9') = ui::typed::command_digit(ev, tx) {
        let nth = digit as usize - '1' as usize;
        let list = &s.windows.get(tx.window_key()).rail_list;
        let agent = rail::order(&s.model, Some(list))
            .get(nth)
            .map(|agent| agent.id.clone());
        if let Some(agent) = agent {
            s.press_alfonso(&agent, tx);
        }
        return true;
    }
    match ev.key {
        Key::Command('n' | 'N') if ev.mods.shift => {
            if !tx.key_repeat() {
                notices_panel::toggle(s, tx);
            }
        }
        Key::Command('p' | 'P') if ev.mods.shift => {
            if !tx.key_repeat() {
                approvals_panel::toggle(s, true, tx);
            }
        }
        Key::Command('\\') => {
            *s.windows.get_mut(tx.window_key()).rail_open =
                !*s.windows.get(tx.window_key()).rail_open
        }
        _ => return false,
    }
    true
}

/// Keys the window takes before the focused control. An open names list
/// takes its keys first so Return picks instead of submitting the box.
/// Then window navigation takes its keys before the global shortcuts.
fn preview_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    log_chord("preview", ev, tx);
    // Escape puts away the explanation over a chat's model line before
    // anything else takes it.
    if chat::fallback::escape_key(s, ev, tx) {
        return true;
    }
    if s.windows.get(tx.window_key()).dialog.is_none()
        && matches!(
            ev.key,
            Key::Text(_) | Key::Backspace | Key::Delete | Key::Command('v' | 'V')
        )
    {
        s.windows.get_mut(tx.window_key()).work_search.leave();
    }
    if approvals_panel::key(s, ev, tx) {
        return true;
    }
    if panes::analytics::range::key(s, ev, tx) || chat::detail::key(s, ev, tx) {
        return true;
    }
    if s.windows.get(tx.window_key()).menu.is_some() || rail::panel::holds_keys(s, tx.window_key())
    {
        return false;
    }
    // The start page stands in place of the panes, which no key arranges then.
    let start = panes::start::shows(s, tx.window_key()).is_some();
    if !start && layout_mode::key(s, ev, tx) {
        return true;
    }
    if !start && chat::pointer_typing::key(s, ev, tx) {
        return true;
    }
    if panes::settings::editor_key(s, ev, tx) {
        return true;
    }
    panes::room_posts::before_key(s, ev, tx);
    composer_mentions::key(s, ev, tx)
        || chat::slash::key(s, ev, tx)
        || panes::sign_ins::condition_shortcut(s, ev, tx)
        || window_key(s, ev, tx)
        || history_key(s, ev, tx)
        || command_shortcut(s, ev, tx)
}

/// Logs a shortcut as the window receives it: the character and modifiers
/// the system's keyboard code made of the press, and which of the window's
/// two handlers saw it. A shortcut that works in a test and not for a person
/// differs exactly here, and nothing else records it. Only chords with the
/// platform's shortcut key are logged, never typed text.
fn log_chord(handler: &str, ev: &KeyEvent, tx: &Tx) {
    if let Key::Command(key) = ev.key
        && !tx.key_repeat()
    {
        let mods = ev.mods;
        alfonso_core::log_line!(
            "key: shortcut {key:?} reached the {handler} handler (shift {}, alt {}, ctrl {}); focus {}",
            mods.shift,
            mods.alt,
            mods.ctrl,
            tx.focused().unwrap_or("nowhere"),
        );
    }
}

/// History also takes its keys while a reading or text field has focus.
fn history_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let mods = ev.mods;
    let forward = if cfg!(target_os = "macos") {
        if mods.alt || mods.shift || mods.ctrl {
            return false;
        }
        match ev.key {
            Key::Command('[') => false,
            Key::Command(']') => true,
            _ => return false,
        }
    } else {
        if !mods.alt || mods.cmd || mods.shift || mods.ctrl || mods.logo {
            return false;
        }
        match ev.key {
            Key::Left => false,
            Key::Right => true,
            _ => return false,
        }
    };
    s.go(forward, tx);
    true
}

/// Takes a mouse's history buttons without replacing presses on children.
/// A primary press that reaches this root was on bare space and drops focus.
/// So the root takes presses, but none a person aims at: it names the arrow,
/// or the hand the window gives whatever takes a press would show over all
/// of its bare space. Nor is it a button to a screen reader, which Rune takes
/// whatever has a press handler for: everything in the window would be read as
/// lying in one button without a name.
fn history_mouse(root: El) -> El {
    use rune::PointerButton::{Back, Forward, Primary};
    root.pointer_buttons([Back, Forward])
        .focusable(false)
        .cursor(rune::Cursor::Default)
        .press_on_down()
        .on_press(|s: &mut App, tx: &mut Tx| match tx.button() {
            Back => s.go(false, tx),
            Forward => s.go(true, tx),
            Primary => tx.blur(),
            _ => {}
        })
        .role("group")
}

/// Whether the keyboard is in a message box, a chat's or a room's. Tab
/// there is the box's own and moves to no pane.
fn in_message_box(s: &App, tx: &Tx) -> bool {
    tx.focus_within("prompt-words")
        || s.view_of(tx.window_key())
            .root
            .panes()
            .iter()
            .any(|(pane, _)| tx.focus_within(&panes::room_posts::box_key(*pane)))
}

/// These shortcuts also work while a text field holds the keyboard.
fn command_shortcut(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.windows.get(tx.window_key()).dialog.is_some()
        || s.windows.get(tx.window_key()).menu.is_some()
        || rail::panel::holds_keys(s, tx.window_key())
        || ev.mods.alt
    {
        return false;
    }
    if chat::shortcuts::key(s, ev, tx) {
        return true;
    }
    if matches!(ev.key, Key::Command('t' | 'T')) {
        if !tx.key_repeat() {
            let action = if ev.mods.shift {
                alfonso_core::views::PageAction::Reopen
            } else {
                alfonso_core::views::PageAction::New
            };
            pages::press(s, action, tx);
        }
        return true;
    }
    if ev.mods.shift {
        return false;
    }
    match ev.key {
        Key::Command('k') => {
            if !tx.key_repeat() {
                tx.instant();
                panes::commands::open(s, tx.window_key());
            }
        }
        Key::Command(',') => panes::commands::press_settings(s, tx),
        _ => return false,
    }
    true
}

/// The window's navigation runs before the focused control, so Tab bypasses
/// Rune's control traversal and a key that dismisses pane letters goes no further.
fn window_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.windows.get(tx.window_key()).dialog.is_some() {
        return false;
    }
    if panes::start::tab_key(s, ev, tx) {
        return true;
    }
    // A quick session covers the page: no key acts on it or its panes, and
    // Tab goes from control to control. So does the start page.
    let covered = s.covered(tx.window_key()) || panes::start::shows(s, tx.window_key()).is_some();
    if !covered && (magic_context::tab_key(s, ev, tx) || layout_mode::pick_key(s, ev, tx)) {
        return true;
    }
    let focused = if covered {
        // None on the start page, which has no panes.
        rail::quick_area::focused_pane(s, tx.window_key())
    } else {
        *s.windows.get(tx.window_key()).focused_pane
    }
    .filter(|&pane| tx.focused() == Some(holder::pane_key(pane).as_str()));
    let mods = ev.mods;
    let extra_modifier = if cfg!(target_os = "macos") {
        mods.ctrl
    } else {
        mods.logo
    };
    if mods.cmd && mods.alt && !mods.shift && !extra_modifier {
        let by = match ev.key {
            Key::Down => 1,
            Key::Up => -1,
            _ => return false,
        };
        let list = &s.windows.get(tx.window_key()).rail_list;
        let order: Vec<&str> = rail::order(&s.model, Some(list))
            .into_iter()
            .map(|agent| agent.id.as_str())
            .collect();
        let current = s
            .current_agent(tx.window_key())
            .unwrap_or(&s.windows.get(tx.window_key()).focus);
        if let Some(at) = window_keys::step_alfonso(&order, &current, by) {
            let agent = order[at].to_owned();
            s.press_alfonso(&agent, tx);
        }
        return true;
    }
    if !covered && ev.key == Key::Tab && !mods.cmd && !mods.alt && !mods.ctrl && !mods.logo {
        if in_message_box(s, tx)
            || s.view_of(tx.window_key()).template_name() == panes::sign_ins::TITLE
            // The place steps through its own controls, as Sign-ins does.
            || s.view_of(tx.window_key()).template_name() == alfonso_core::panes::projects::TITLE
            || panes::backup::shows_setup(s, tx.window_key())
        {
            return false;
        }
        // The Catalog's side has buttons, and its tools' own controls.
        if let Some(taken) = panes::catalog::tab(s, mods.shift, tx) {
            return taken;
        }
        let panes = s.shown_panes(tx.window_key());
        let current = s
            .windows
            .get(tx.window_key())
            .focused_pane
            .and_then(|pane| panes.iter().position(|(id, _)| *id == pane));
        if let Some((pane, views::Component::Settings)) = current.map(|at| panes[at]) {
            return panes::settings::appearance_tab(s, pane, mods.shift, tx);
        }
        // Tab steps through the permission controls as it does in
        // Sign-ins & keys. Without the history tabs, and with no row that
        // can wait for the person, it moves by pane.
        if matches!(
            current.map(|at| panes[at]),
            Some((_, views::Component::Permissions))
        ) && panes::permissions::tabs_through(s, s.windows.id_of(tx.window_key()))
        {
            return false;
        }
        if let Some((pane, views::Component::Analytics)) = current.map(|at| panes[at])
            && panes::analytics::tab_key(s, pane, mods.shift, tx)
        {
            return true;
        }
        // The key an automation waits for is added in its details, whose
        // form Tab moves through before it goes on to the next pane.
        if let Some((pane, views::Component::FlowDetails)) = current.map(|at| panes[at])
            && panes::flow_details::tab_key(s, pane, mods.shift, tx)
        {
            return true;
        }
        // The question about what is unpaired with a computer has ticks and
        // buttons, which Tab moves through before it goes on.
        if let Some((pane, views::Component::Computers)) = current.map(|at| panes[at])
            && panes::computers::tab_key(s, pane, mods.shift, tx)
        {
            return true;
        }
        // The buttons of Backup & Restore, of CortexKit's status and of an
        // archived Fonso's card, and in a room Repair and what stands under a
        // write that didn't go through, come before the next pane.
        if let Some((pane, component)) = current.map(|at| panes[at])
            && panes::stops::tab_key(s, component, pane, mods.shift, tx)
        {
            return true;
        }
        // Budgets' controls change with its rows and the dialogs it opens:
        // Tab steps through them in the order they are drawn, as on
        // Projects, rather than on to the next pane. So does Runs, whose
        // headings for calls outside any execution Tab must reach.
        if let Some((_, views::Component::Analytics)) = current.map(|at| panes[at])
            && matches!(
                s.data.analytics.tab,
                alfonso_core::analytics::Tab::Budgets | alfonso_core::analytics::Tab::Runs
            )
        {
            return false;
        }
        let by = if mods.shift { -1 } else { 1 };
        if let Some(at) = window_keys::step(panes.len(), current, by) {
            crate::ui::focus(tx, holder::pane_key(panes[at].0));
        }
        return true;
    }
    let navigating =
        focused.is_some() || tx.focused().is_none() || panes::catalog::on_side_control(s, tx);
    if navigating && rail::split::key(s, ev, tx) {
        return true;
    }
    let bracket = ui::typed::sign(ev).filter(|sign| matches!(*sign, "]" | "["));
    if !navigating || mods != Mods::default() && bracket.is_none() {
        return false;
    }
    let Key::Text(key) = &ev.key else {
        return false;
    };
    match key.as_str() {
        "g" if !covered => *s.windows.get_mut(tx.window_key()).pane_letters = true,
        "]" | "[" => {
            let by = if key == "]" { 1 } else { -1 };
            let pages = s
                .views()
                .iter()
                .map(|view| view.reach() == Some(Reach::Tab));
            let at = s.shown_index(tx.window_key());
            // The only page steps to itself, which leaves a session over it alone.
            if let Some(next) = window_keys::step_view(pages, at, by).filter(|&next| next != at) {
                s.press_view(&s.views()[next].id.clone(), tx);
            }
        }
        _ => return false,
    }
    true
}

/// A scene: its name on the command line, and what it does to the state a
/// window opens with.
type Scene = (&'static str, fn(&mut App));

mod start_scenes;

use panes::ask_dialog::scenes::{self as ask_photos, ApprovalScene};
use panes::document::scenes as documents;

use dialog::call::scenes::shells as shells_scene;
/// Named starting states for pictures: `--scene collapsed --snap rail.png`.
use panes::computers::desktop::scenes::{Step as DesktopStep, show as desktop_scene};

const SCENES: &[Scene] = &[
    ("chat-start-failed", start_scenes::failed),
    ("chat-start-retrying", start_scenes::retrying),
    ("chat-start-waiting", start_scenes::waiting),
    ("chat-start-permission", start_scenes::permission),
    ("chat-start-rail", start_scenes::rail),
    ("chat-start-fleet", start_scenes::fleet),
    ("chat-start-details", start_scenes::details),
    ("chat-start-long", start_scenes::long),
    ("avatar-sizes", creatures::scenes::show),
    ("call-raw", |s| dialog::call::scenes::show(s, "raw")),
    ("call-tool", |s| dialog::call::scenes::show(s, "tool")),
    ("call-tool-removed", |s| {
        dialog::call::scenes::show(s, "tool-removed")
    }),
    ("call-no-view", |s| dialog::call::scenes::show(s, "no-view")),
    ("call-command", |s| dialog::call::scenes::show(s, "command")),
    ("call-command-failed", shells_scene::failed),
    ("call-command-background", shells_scene::background),
    ("call-command-running", shells_scene::held_running),
    ("call-command-streaming", shells_scene::streaming),
    ("call-command-detached", shells_scene::detached),
    ("call-storyboard-shell-running", shells_scene::running),
    ("call-storyboard-shell-printing", shells_scene::printing),
    ("call-storyboard-shell-watching", shells_scene::watching),
    ("call-storyboard-shell-ended", shells_scene::ended),
    ("call-storyboard-shell-raw", shells_scene::raw),
    ("call-storyboard-shell-long", shells_scene::long),
    ("call-storyboard-shell-stop", shells_scene::stop_ready),
    ("call-storyboard-shell-stopping", shells_scene::stopping),
    (
        "call-storyboard-shell-stop-refused",
        shells_scene::stop_refused,
    ),
    (
        "call-storyboard-shell-stopped",
        shells_scene::stopped_by_you,
    ),
    ("call-read", |s| dialog::call::scenes::show(s, "read")),
    ("call-write-file", |s| {
        dialog::call::scenes::write_file(s, false)
    }),
    ("call-write-file-menu", |s| {
        dialog::call::scenes::write_file(s, true)
    }),
    ("call-read-not-sent", |s| {
        dialog::call::scenes::show_not_sent(s, "read")
    }),
    ("call-aft-numbered-sparse", |s| {
        dialog::call::scenes::show(s, "aft-numbered-sparse")
    }),
    ("call-aft-bash-status", |s| {
        dialog::call::scenes::show(s, "aft-bash-status")
    }),
    ("call-aft-bash-watch", |s| {
        dialog::call::scenes::show(s, "aft-bash-watch")
    }),
    ("call-aft-bash-waiting", |s| {
        dialog::call::scenes::show(s, "aft-bash-waiting")
    }),
    ("call-aft-bash-kill", |s| {
        dialog::call::scenes::show(s, "aft-bash-kill")
    }),
    ("call-aft-bash-write", |s| {
        dialog::call::scenes::show(s, "aft-bash-write")
    }),
    ("call-aft-read", |s| {
        dialog::call::scenes::show(s, "aft-read")
    }),
    ("call-aft-read-waiting", dialog::call::scenes::show_waiting),
    ("call-aft-read-python", |s| {
        dialog::call::scenes::show(s, "aft-read-python")
    }),
    ("call-aft-read-json", |s| {
        dialog::call::scenes::show(s, "aft-read-json")
    }),
    ("call-aft-read-unknown", |s| {
        dialog::call::scenes::show(s, "aft-read-unknown")
    }),
    ("call-aft-read-folder", |s| {
        dialog::call::scenes::show(s, "aft-read-folder")
    }),
    ("call-aft-read-picture", |s| {
        dialog::call::scenes::show(s, "aft-read-picture")
    }),
    ("call-aft-read-refused", |s| {
        dialog::call::scenes::show(s, "aft-read-refused")
    }),
    ("call-aft-read-running", |s| {
        dialog::call::scenes::show(s, "aft-read-running")
    }),
    ("call-aft-grep", |s| {
        dialog::call::scenes::show(s, "aft-grep")
    }),
    ("call-aft-grep-languages", |s| {
        dialog::call::scenes::show(s, "aft-grep-languages")
    }),
    ("call-aft-search", |s| {
        dialog::call::scenes::show(s, "aft-search")
    }),
    ("call-aft-ast-search", |s| {
        dialog::call::scenes::show(s, "aft-ast-search")
    }),
    ("call-aft-glob", |s| {
        dialog::call::scenes::show(s, "aft-glob")
    }),
    ("call-aft-outline", |s| {
        dialog::call::scenes::show(s, "aft-outline")
    }),
    ("call-aft-zoom", |s| {
        dialog::call::scenes::show(s, "aft-zoom")
    }),
    ("call-aft-zoom-two-files", |s| {
        dialog::call::scenes::show(s, "aft-zoom-two-files")
    }),
    ("call-aft-zoom-one-file", |s| {
        dialog::call::scenes::show(s, "aft-zoom-one-file")
    }),
    ("call-aft-zoom-incomplete", |s| {
        dialog::call::scenes::show(s, "aft-zoom-incomplete")
    }),
    ("call-aft-zoom-calls", |s| {
        dialog::call::scenes::show(s, "aft-zoom-calls")
    }),
    ("call-aft-callgraph", |s| {
        dialog::call::scenes::show(s, "aft-callgraph")
    }),
    ("call-aft-inspect", |s| {
        dialog::call::scenes::show(s, "aft-inspect")
    }),
    ("call-aft-conflicts", |s| {
        dialog::call::scenes::show(s, "aft-conflicts")
    }),
    ("call-aft-import", |s| {
        dialog::call::scenes::show(s, "aft-import")
    }),
    ("call-aft-safety", |s| {
        dialog::call::scenes::show(s, "aft-safety")
    }),
    ("call-aft-delete", |s| {
        dialog::call::scenes::show(s, "aft-delete")
    }),
    ("call-aft-move", |s| {
        dialog::call::scenes::show(s, "aft-move")
    }),
    ("call-aft-long", |s| {
        dialog::call::scenes::show(s, "aft-long")
    }),
    ("call-read-picture", |s| {
        dialog::call::scenes::show(s, "read-picture")
    }),
    ("call-read-picture-reading", |s| {
        dialog::call::scenes::show(s, "read-picture-reading")
    }),
    ("call-read-picture-wide", |s| {
        dialog::call::scenes::show(s, "read-picture-wide")
    }),
    ("call-read-picture-tall", |s| {
        dialog::call::scenes::show(s, "read-picture-tall")
    }),
    ("call-read-picture-refused", |s| {
        dialog::call::scenes::show(s, "read-picture-refused")
    }),
    ("call-search", |s| dialog::call::scenes::show(s, "search")),
    ("call-message", |s| dialog::call::scenes::show(s, "message")),
    ("call-post", |s| dialog::call::scenes::show(s, "post")),
    ("call-worker", |s| dialog::call::scenes::show(s, "worker")),
    ("call-worker-sidekick", |s| {
        dialog::call::scenes::show(s, "worker-sidekick")
    }),
    ("call-board", |s| dialog::call::scenes::show(s, "board")),
    ("call-prefrontal-board-show", |s| {
        dialog::call::scenes::show(s, "prefrontal-board-show")
    }),
    ("call-prefrontal-board-update", |s| {
        dialog::call::scenes::show(s, "prefrontal-board-update")
    }),
    ("call-prefrontal-board-refused", |s| {
        dialog::call::scenes::show(s, "prefrontal-board-refused")
    }),
    ("call-prefrontal-work-run", |s| {
        dialog::call::scenes::show(s, "prefrontal-work-run")
    }),
    ("call-prefrontal-work-settle", |s| {
        dialog::call::scenes::show(s, "prefrontal-work-settle")
    }),
    ("call-prefrontal-work-list", |s| {
        dialog::call::scenes::show(s, "prefrontal-work-list")
    }),
    ("call-prefrontal-work-prompt", |s| {
        dialog::call::scenes::show(s, "prefrontal-work-prompt")
    }),
    ("call-prefrontal-work-show", |s| {
        dialog::call::scenes::show(s, "prefrontal-work-show")
    }),
    ("call-prefrontal-submit-result", |s| {
        dialog::call::scenes::show(s, "prefrontal-submit-result")
    }),
    ("call-prefrontal-work-transcript", |s| {
        dialog::call::scenes::show(s, "prefrontal-work-transcript")
    }),
    ("call-prefrontal-work-wait", |s| {
        dialog::call::scenes::show(s, "prefrontal-work-wait")
    }),
    ("call-prefrontal-work-cancel", |s| {
        dialog::call::scenes::show(s, "prefrontal-work-cancel")
    }),
    ("call-prefrontal-work-pause", |s| {
        dialog::call::scenes::show(s, "prefrontal-work-pause")
    }),
    ("call-prefrontal-work-resume", |s| {
        dialog::call::scenes::show(s, "prefrontal-work-resume")
    }),
    ("call-prefrontal-work-reject", |s| {
        dialog::call::scenes::show(s, "prefrontal-work-reject")
    }),
    ("call-prefrontal-work-discard", |s| {
        dialog::call::scenes::show(s, "prefrontal-work-discard")
    }),
    ("call-prefrontal-sidekick", |s| {
        dialog::call::scenes::show(s, "prefrontal-sidekick")
    }),
    ("call-prefrontal-sidekick-pending", |s| {
        dialog::call::scenes::show(s, "prefrontal-sidekick-pending")
    }),
    ("call-prefrontal-ask-create", |s| {
        dialog::call::scenes::show(s, "prefrontal-ask-create")
    }),
    ("call-prefrontal-ask-form", |s| {
        dialog::call::scenes::show(s, "prefrontal-ask-form")
    }),
    ("call-prefrontal-ask-append", |s| {
        dialog::call::scenes::show(s, "prefrontal-ask-append")
    }),
    ("call-prefrontal-ask-update", |s| {
        dialog::call::scenes::show(s, "prefrontal-ask-update")
    }),
    ("call-prefrontal-ask-dismiss", |s| {
        dialog::call::scenes::show(s, "prefrontal-ask-dismiss")
    }),
    ("call-prefrontal-ask-read", |s| {
        dialog::call::scenes::show(s, "prefrontal-ask-read")
    }),
    ("call-prefrontal-ask-list", |s| {
        dialog::call::scenes::show(s, "prefrontal-ask-list")
    }),
    ("call-prefrontal-notify", |s| {
        dialog::call::scenes::show(s, "prefrontal-notify")
    }),
    ("call-prefrontal-athena", |s| {
        dialog::call::scenes::show(s, "prefrontal-athena")
    }),
    ("call-prefrontal-athena-view", |s| {
        dialog::call::scenes::show(s, "prefrontal-athena-view")
    }),
    ("call-prefrontal-review", |s| {
        dialog::call::scenes::show(s, "prefrontal-review")
    }),
    ("call-prefrontal-peer-send", |s| {
        dialog::call::scenes::show(s, "prefrontal-peer-send")
    }),
    ("call-prefrontal-peer-inbox", |s| {
        dialog::call::scenes::show(s, "prefrontal-peer-inbox")
    }),
    ("call-prefrontal-peer-inbox-read", |s| {
        dialog::call::scenes::show(s, "prefrontal-peer-inbox-read")
    }),
    ("call-prefrontal-peer-list", |s| {
        dialog::call::scenes::show(s, "prefrontal-peer-list")
    }),
    ("call-prefrontal-inbox", |s| {
        dialog::call::scenes::show(s, "prefrontal-inbox")
    }),
    ("call-prefrontal-room-post", |s| {
        dialog::call::scenes::show(s, "prefrontal-room-post")
    }),
    ("call-prefrontal-room-wait", |s| {
        dialog::call::scenes::show(s, "prefrontal-room-wait")
    }),
    ("call-prefrontal-room-create", |s| {
        dialog::call::scenes::show(s, "prefrontal-room-create")
    }),
    ("call-prefrontal-room-invite", |s| {
        dialog::call::scenes::show(s, "prefrontal-room-invite")
    }),
    ("call-prefrontal-room-join", |s| {
        dialog::call::scenes::show(s, "prefrontal-room-join")
    }),
    ("call-prefrontal-room-leave", |s| {
        dialog::call::scenes::show(s, "prefrontal-room-leave")
    }),
    ("call-prefrontal-room-mute", |s| {
        dialog::call::scenes::show(s, "prefrontal-room-mute")
    }),
    ("call-prefrontal-room-list", |s| {
        dialog::call::scenes::show(s, "prefrontal-room-list")
    }),
    ("call-prefrontal-knowhow-search", |s| {
        dialog::call::scenes::show(s, "prefrontal-knowhow-search")
    }),
    ("call-prefrontal-knowhow-skill", |s| {
        dialog::call::scenes::show(s, "prefrontal-knowhow-skill")
    }),
    ("call-prefrontal-long", |s| {
        dialog::call::scenes::show(s, "prefrontal-long")
    }),
    ("call-inspect", |s| dialog::call::scenes::show(s, "inspect")),
    ("call-board-update", |s| {
        dialog::call::scenes::show(s, "board-update")
    }),
    ("call-archive-search", |s| {
        dialog::call::scenes::show(s, "archive-search")
    }),
    ("call-archive-expand", |s| {
        dialog::call::scenes::show(s, "archive-expand")
    }),
    ("call-archive-memory", |s| {
        dialog::call::scenes::show(s, "archive-memory")
    }),
    ("call-all-parts-long", |s| {
        dialog::call::scenes::show(s, "all-parts-long")
    }),
    ("call-no-view-says-so", |s| {
        dialog::call::scenes::show(s, "no-view-says-so")
    }),
    ("call-page-reading", |s| {
        dialog::call::scenes::show(s, "page-reading")
    }),
    ("call-module-page", |s| {
        dialog::call::scenes::show(s, "module-page")
    }),
    ("call-changes-wide", |s| {
        dialog::call::scenes::show(s, "changes-wide")
    }),
    ("call-changes-narrow", |s| {
        dialog::call::scenes::show(s, "changes-narrow")
    }),
    ("call-changes-new-file", |s| {
        dialog::call::scenes::show(s, "changes-new-file")
    }),
    ("call-changes-no-diff", |s| {
        dialog::call::scenes::show(s, "changes-no-diff")
    }),
    ("call-changes-several", |s| {
        dialog::call::scenes::show(s, "changes-several")
    }),
    ("call-changes-failed", |s| {
        dialog::call::scenes::show(s, "changes-failed")
    }),
    ("call-control", |s| dialog::call::scenes::show(s, "control")),
    ("call-control-refused", |s| {
        dialog::call::scenes::show(s, "control-refused")
    }),
    ("call-long", |s| dialog::call::scenes::show(s, "long")),
    ("call-mc-search", |s| {
        dialog::call::scenes::show(s, "mc-search")
    }),
    ("call-mc-expand", |s| {
        dialog::call::scenes::show(s, "mc-expand")
    }),
    ("call-mc-memory", |s| {
        dialog::call::scenes::show(s, "mc-memory")
    }),
    ("call-mc-note", |s| dialog::call::scenes::show(s, "mc-note")),
    ("call-note-words", |s| dialog::call::scenes::show(s, "note")),
    ("call-mc-reduce", |s| {
        dialog::call::scenes::show(s, "mc-reduce")
    }),
    ("call-program-return", |s| {
        dialog::call::scenes::show(s, "program-return")
    }),
    ("call-program-long", |s| {
        dialog::call::scenes::show(s, "program-long")
    }),
    ("call-flow-reminder", |s| {
        dialog::call::scenes::show(s, "flow-reminder")
    }),
    ("call-web-results", |s| {
        dialog::call::scenes::show(s, "web-results")
    }),
    ("call-code-results", |s| {
        dialog::call::scenes::show(s, "code-results")
    }),
    ("call-browser-page", |s| {
        dialog::call::scenes::show(s, "browser-page")
    }),
    ("call-browser-picture", |s| {
        dialog::call::scenes::show(s, "browser-picture")
    }),
    ("call-browser-picture-shown", |s| {
        dialog::call::scenes::show(s, "browser-picture-shown")
    }),
    ("call-desktop-screen", |s| {
        dialog::call::scenes::show(s, "desktop-screen")
    }),
    ("call-desktop-refused", |s| {
        dialog::call::scenes::show(s, "desktop-refused")
    }),
    ("call-rest-long", |s| {
        dialog::call::scenes::show(s, "rest-long")
    }),
    ("ask-names", |s| ask_photos::names(s, false)),
    ("ask-names-long", |s| ask_photos::names(s, true)),
    ("ask-quote", ask_photos::quote),
    ("ask-photos", |s| {
        ask_photos::show(s, ask_photos::Scene::Answer)
    }),
    ("ask-form-photo", |s| {
        ask_photos::show(s, ask_photos::Scene::Form)
    }),
    ("ask-photos-refused", |s| {
        ask_photos::show(s, ask_photos::Scene::Refused)
    }),
    ("ask-answer-refused", ask_photos::refused_answer),
    ("ask-answer-not-sent", ask_photos::refused_while_closed),
    ("ask-dismiss-refused-here", ask_photos::dismiss_refused_here),
    ("ask-dismiss-withheld-paired", |s| {
        ask_photos::dismiss_withheld_paired(s, "Shed")
    }),
    ("ask-dismiss-withheld-paired-long", |s| {
        ask_photos::dismiss_withheld_paired(s, "Workshop Mac Studio in the Barn")
    }),
    ("ask-photos-wide", |s| {
        ask_photos::show(s, ask_photos::Scene::Wide)
    }),
    ("ask-photos-narrow", |s| {
        ask_photos::show(s, ask_photos::Scene::Narrow)
    }),
    ("ask-photos-split", |s| {
        ask_photos::show(s, ask_photos::Scene::Split)
    }),
    ("ask-photos-long", |s| {
        ask_photos::show(s, ask_photos::Scene::Long)
    }),
    ("ask-file-menu", |s| ask_scene(s, AskScene::Files)),
    (chat::scenes::call_card::CHAT, chat::scenes::call_card::chat),
    (chat::scenes::call_card::PAGE, chat::scenes::call_card::page),
    (
        chat::scenes::call_card::LONG,
        chat::scenes::call_card::long_page,
    ),
    (
        chat::scenes::call_card::LOST,
        chat::scenes::call_card::not_kept,
    ),
    ("conversation-ringed", |s| {
        dialog::conversation::scenes::show(s, dialog::conversation::scenes::Scene::Ringed)
    }),
    ("conversation-middle", |s| {
        dialog::conversation::scenes::show(s, dialog::conversation::scenes::Scene::Middle)
    }),
    ("conversation-missing", |s| {
        dialog::conversation::scenes::show(s, dialog::conversation::scenes::Scene::Missing)
    }),
    ("conversation-refused", |s| {
        dialog::conversation::scenes::show(s, dialog::conversation::scenes::Scene::Refused)
    }),
    ("conversation-one", |s| {
        dialog::conversation::scenes::show(s, dialog::conversation::scenes::Scene::One)
    }),
    ("conversation-long", |s| {
        dialog::conversation::scenes::show(s, dialog::conversation::scenes::Scene::Long)
    }),
    ("model-dialog", |s| {
        dialog::agent_scenes::model(s, dialog::agent_scenes::Model::Rest)
    }),
    ("model-search", |s| {
        dialog::agent_scenes::model(s, dialog::agent_scenes::Model::Search)
    }),
    ("model-picked", |s| {
        dialog::agent_scenes::model(s, dialog::agent_scenes::Model::Picked)
    }),
    ("model-refused", |s| {
        dialog::agent_scenes::model(s, dialog::agent_scenes::Model::Refused)
    }),
    ("model-long", |s| {
        dialog::agent_scenes::model(s, dialog::agent_scenes::Model::Long)
    }),
    ("model-paid", |s| {
        dialog::agent_scenes::model(s, dialog::agent_scenes::Model::Paid)
    }),
    ("model-paid-open", |s| {
        dialog::agent_scenes::model(s, dialog::agent_scenes::Model::PaidOpen)
    }),
    ("model-paid-in-use", |s| {
        dialog::agent_scenes::model(s, dialog::agent_scenes::Model::PaidInUse)
    }),
    ("model-sample-all", |s| {
        dialog::agent_scenes::model_sample(s, dialog::agent_scenes::Sample::All)
    }),
    ("model-sample-search", |s| {
        dialog::agent_scenes::model_sample(s, dialog::agent_scenes::Sample::Search)
    }),
    ("model-sample-paid", |s| {
        dialog::agent_scenes::model_sample(s, dialog::agent_scenes::Sample::Paid)
    }),
    ("model-sample-router", |s| {
        dialog::agent_scenes::model_sample(s, dialog::agent_scenes::Sample::Router)
    }),
    ("model-sample-only", |s| {
        dialog::agent_scenes::model_sample(s, dialog::agent_scenes::Sample::Only)
    }),
    ("stop-all-dialog", |s| {
        dialog::agent_scenes::stop(s, dialog::agent_scenes::Stop::Rest)
    }),
    ("stop-all-holding", |s| {
        dialog::agent_scenes::stop(s, dialog::agent_scenes::Stop::Holding)
    }),
    ("stop-all-ended", |s| {
        dialog::agent_scenes::stop(s, dialog::agent_scenes::Stop::Ended)
    }),
    ("stop-all-failed", |s| {
        dialog::agent_scenes::stop(s, dialog::agent_scenes::Stop::Failed)
    }),
    ("work-older-campaigns", panes::work::scenes::campaigns),
    ("work-older-failed", panes::work::scenes::failed),
    ("work-older-long", panes::work::scenes::long),
    ("lay-mode", |s| layout_mode::scene(s, "mode")),
    ("lay-split", |s| layout_mode::scene(s, "split")),
    ("lay-split-after", |s| layout_mode::scene(s, "split-after")),
    ("lay-tabs", |s| layout_mode::scene(s, "tabs")),
    ("lay-zoom", |s| layout_mode::scene(s, "zoom")),
    ("lay-group", |s| layout_mode::scene(s, "group")),
    ("lay-drag", |s| layout_mode::scene(s, "drag")),
    ("lay-long", |s| layout_mode::scene(s, "long")),
    ("settings-appearance", |s| {
        panes::settings::scene(s, panes::settings::Scene::Appearance)
    }),
    ("settings-appearance-warm", |s| {
        s.pick_theme(alfonso_core::appearance::Theme::Warm);
        panes::settings::scene(s, panes::settings::Scene::Appearance)
    }),
    ("settings-fields", |s| {
        panes::settings::scene(s, panes::settings::Scene::ManyFields)
    }),
    ("settings-refused", |s| {
        panes::settings::scene(s, panes::settings::Scene::Refused)
    }),
    ("settings-project-waits", |s| {
        panes::settings::scene(s, panes::settings::Scene::ProjectWaits)
    }),
    ("settings-ungated", |s| {
        panes::settings::scene(s, panes::settings::Scene::Ungated)
    }),
    ("settings-no-link", |s| {
        panes::settings::scene(s, panes::settings::Scene::NoLink)
    }),
    ("settings-long", |s| {
        panes::settings::scene(s, panes::settings::Scene::Long)
    }),
    ("settings-changed", |s| {
        panes::settings::scene(s, panes::settings::Scene::Changed)
    }),
    ("settings-invalid", |s| {
        panes::settings::scene(s, panes::settings::Scene::Invalid)
    }),
    ("settings-review", |s| {
        panes::settings::scene(s, panes::settings::Scene::Review)
    }),
    ("settings-review-refused", |s| {
        panes::settings::scene(s, panes::settings::Scene::ReviewRefused)
    }),
    ("settings-review-waiting", |s| {
        panes::settings::scene(s, panes::settings::Scene::ReviewWaiting)
    }),
    ("settings-review-failed", |s| {
        panes::settings::scene(s, panes::settings::Scene::ReviewFailed)
    }),
    ("settings-review-long", |s| {
        panes::settings::scene(s, panes::settings::Scene::ReviewLong)
    }),
    ("settings-spending", |s| {
        panes::settings::spending_scene(s, panes::settings::SpendingPicture::Set)
    }),
    ("settings-spending-card", |s| {
        panes::settings::spending_scene(s, panes::settings::SpendingPicture::Card)
    }),
    ("settings-spending-unpriced", |s| {
        panes::settings::spending_scene(s, panes::settings::SpendingPicture::Unpriced)
    }),
    ("settings-spending-edit", |s| {
        panes::settings::spending_scene(s, panes::settings::SpendingPicture::Edit)
    }),
    ("settings-spending-inherited", |s| {
        panes::settings::spending_scene(s, panes::settings::SpendingPicture::Inherited)
    }),
    ("settings-spending-first", |s| {
        panes::settings::spending_scene(s, panes::settings::SpendingPicture::First)
    }),
    ("settings-spending-none", |s| {
        panes::settings::spending_scene(s, panes::settings::SpendingPicture::None)
    }),
    ("settings-spending-tighten", |s| {
        panes::settings::spending_scene(s, panes::settings::SpendingPicture::Tighten)
    }),
    ("settings-spending-waiting", |s| {
        panes::settings::spending_scene(s, panes::settings::SpendingPicture::Waiting)
    }),
    ("settings-spending-declined", |s| {
        panes::settings::spending_scene(s, panes::settings::SpendingPicture::Declined)
    }),
    ("settings-spending-not-running", |s| {
        panes::settings::spending_scene(s, panes::settings::SpendingPicture::NotRunning)
    }),
    ("settings-spending-old", |s| {
        panes::settings::spending_scene(s, panes::settings::SpendingPicture::TooOld)
    }),
    // The whole page again, for a window under 600 points wide.
    ("settings-spending-narrow", |s| {
        panes::settings::spending_scene(s, panes::settings::SpendingPicture::Edit)
    }),
    ("settings-aft", |s| {
        panes::settings::aft_scene(s, panes::settings::Aft::Rest)
    }),
    ("settings-aft-search", |s| {
        panes::settings::aft_scene(s, panes::settings::Aft::Search)
    }),
    ("settings-aft-edit", |s| {
        panes::settings::aft_scene(s, panes::settings::Aft::Edit)
    }),
    // The search picture again, for a window under 600 points wide.
    ("settings-aft-narrow", |s| {
        panes::settings::aft_scene(s, panes::settings::Aft::Search)
    }),
    // Voice and Media's request limits: the Add sheet, the sheet once
    // every provider has a limit, and the saved limits listed.
    ("settings-media-limit", |s| {
        use panes::settings::sheet::scenes::{Limits, scene};
        scene(s, Limits::Sheet);
    }),
    ("settings-media-limit-all", |s| {
        use panes::settings::sheet::scenes::{Limits, scene};
        scene(s, Limits::AllLimited);
    }),
    ("settings-media-limit-list", |s| {
        use panes::settings::sheet::scenes::{Limits, scene};
        scene(s, Limits::Listed);
    }),
    ("document-markdown", |s| {
        documents::standalone(s, documents::MARKDOWN_PATH, None)
    }),
    ("document-markdown-tasks", documents::tasks),
    ("document-find", |s| {
        documents::find(s, documents::FindScene::Markdown)
    }),
    ("document-find-none", |s| {
        documents::find(s, documents::FindScene::None)
    }),
    ("document-find-narrow", |s| {
        documents::find(s, documents::FindScene::Narrow)
    }),
    ("document-find-source", |s| {
        documents::find(s, documents::FindScene::Source)
    }),
    ("document-find-notes", |s| {
        documents::find(s, documents::FindScene::Notes)
    }),
    ("document-find-ask", |s| {
        documents::find(s, documents::FindScene::Ask)
    }),
    ("notes-rest", source::magic_context::NotesScene::rest),
    ("notes-preview", source::magic_context::NotesScene::preview),
    ("notes-open", source::magic_context::NotesScene::open),
    ("notes-empty", source::magic_context::NotesScene::empty),
    ("notes-refused", source::magic_context::NotesScene::refused),
    ("document-notes", |s| {
        documents::note_scene(s, documents::NoteScene::Rest)
    }),
    ("document-notes-selection", |s| {
        documents::note_scene(s, documents::NoteScene::Selection)
    }),
    ("document-notes-cards", |s| {
        documents::note_scene(s, documents::NoteScene::Cards)
    }),
    ("document-notes-narrow", |s| {
        documents::note_scene(s, documents::NoteScene::Narrow)
    }),
    ("document-notes-kept", |s| {
        documents::note_scene(s, documents::NoteScene::Kept)
    }),
    ("document-notes-refused", |s| {
        documents::note_scene(s, documents::NoteScene::Refused)
    }),
    ("document-notes-long", |s| {
        documents::note_scene(s, documents::NoteScene::Long)
    }),
    ("document-source", |s| {
        documents::standalone(s, documents::SOURCE_PATH, Some(120))
    }),
    ("reader-rust-source", |s| documents::source_width(s, None)),
    ("reader-open-in", documents::open_in_menu),
    ("reader-html-source", documents::embedded_html_source),
    ("reader-narrow-width", |s| {
        documents::source_width(s, Some(alfonso_core::panes::ask_dialog::NARROWEST))
    }),
    ("reader-wide-width", |s| {
        documents::source_width(s, Some(1450.))
    }),
    ("chat-two-file-chips", |s| {
        crate::chat::files::scene_chips(s, false);
    }),
    ("document-page-without-window", |s| {
        panes::document::native_page::scene(s, false)
    }),
    ("document-page-source", |s| {
        panes::document::native_page::scene(s, true)
    }),
    ("document-video", documents::video),
    ("document-picture-fit", |s| documents::large_picture(s, 0)),
    ("document-picture-100", |s| documents::large_picture(s, 100)),
    ("document-picture-300", |s| documents::large_picture(s, 300)),
    ("document-picture", |s| {
        documents::standalone(s, documents::IMAGE_PATH, None)
    }),
    ("document-binary", |s| {
        documents::standalone(s, documents::UNKNOWN_PATH, None)
    }),
    ("document-long", documents::long),
    ("changes-card", |s| {
        documents::changes(s, documents::ChangesScene::Card)
    }),
    ("changes-wide", |s| {
        documents::changes(s, documents::ChangesScene::Open)
    }),
    ("changes-medium", |s| {
        documents::changes(s, documents::ChangesScene::Open)
    }),
    ("changes-narrow", |s| {
        documents::changes(s, documents::ChangesScene::Open)
    }),
    ("changes-one-column", |s| {
        documents::changes(s, documents::ChangesScene::OneColumn)
    }),
    ("changes-later", |s| {
        documents::changes(s, documents::ChangesScene::Later)
    }),
    ("changes-reading", |s| {
        documents::changes(s, documents::ChangesScene::Reading)
    }),
    ("changes-failed", |s| {
        documents::changes(s, documents::ChangesScene::Failed)
    }),
    ("changes-long", |s| {
        documents::changes(s, documents::ChangesScene::Long)
    }),
    ("document-ask-list", |s| documents::attached(s, None)),
    ("document-ask-markdown", |s| documents::attached(s, Some(0))),
    ("document-ask-comparison", |s| {
        documents::revision(s, None, false)
    }),
    ("document-ask-comparison-only", |s| {
        documents::revision(
            s,
            Some(alfonso_core::markdown_changes::view::Action::Only),
            false,
        )
    }),
    ("document-ask-comparison-source", |s| {
        documents::revision(
            s,
            Some(alfonso_core::markdown_changes::view::Action::Source),
            false,
        )
    }),
    ("document-ask-comparison-long", |s| {
        documents::revision(
            s,
            Some(alfonso_core::markdown_changes::view::Action::Only),
            true,
        )
    }),
    ("document-ask-html", |s| documents::attached(s, Some(1))),
    ("document-ask-picture", |s| documents::attached(s, Some(2))),
    ("pane-letters", |s| {
        s.show_page("Focus");
        *s.windows.scene_mut().pane_letters = true;
    }),
    ("focus", |_| {}),
    // The Focus page as a views file saved while a divider could still
    // squeeze the chat's column to 60 points left it. The chat is drawn at
    // its least width all the same, and the page keeps what it saved.
    ("focus-chat-squeezed", |s| {
        s.show_page("Focus");
        let page = s.windows.scene_mut().pages.shown.clone();
        s.edit_page(state::SCENE, &page, false, |shown| {
            shown.edit_root(|root| {
                let row = views::NodeView::split_mut(root, "v.g")?;
                for (child, points) in row.iter_mut().zip([1000., 60., 310.]) {
                    child.size = views::Extent::Fr(points);
                }
                Some(())
            })
        });
    }),
    ("status-chat", |s| {
        s.show_page("Focus");
        status_focus(s, Component::is_chat);
    }),
    ("status-link-lost", |s| {
        *s.data.link = alfonso_core::wire::Link::Connected {
            modules: 3,
            ready: 3,
        };
        source::connection::connection_changed(
            &mut s.data,
            subc_client_rs::ConnectionState::Dropped,
        );
    }),
    ("status-board", |s| {
        s.show_page("Focus");
        status_focus(s, |c| c == Component::Board);
    }),
    ("status-letters", |s| {
        s.show_page("Focus");
        status_focus(s, Component::is_chat);
        *s.windows.scene_mut().pane_letters = true;
    }),
    ("history-behind", |s| history_scene(s, false, false)),
    ("history-ahead", |s| history_scene(s, true, false)),
    ("history-waiting", |s| {
        history_scene(s, true, true);
        s.edit_shown(|page| page.set_title("Transcripts for the observatory rollout".into()));
        if let Some(agent) = s
            .model
            .agents
            .iter_mut()
            .find(|agent| agent.id == *s.windows.scene().focus)
        {
            agent.name = "Observatory Release Coordinator".into();
        }
        panes::commands::open(s, crate::state::SCENE);
        panes::commands::scene_query(s, "observatory");
    }),
    ("collapsed", |s| *s.windows.scene_mut().rail_open = false),
    ("transcripts", |s| s.show_page("Transcripts")),
    ("chat-files-mixed", chat::scenes::mixed),
    (
        "chat-staged-picture-open",
        chat::scenes::staged_picture_open,
    ),
    ("chat-files-four", chat::scenes::four),
    ("chat-files-wrap", chat::scenes::wrap),
    ("chat-files-left-out", chat::scenes::left_out),
    ("chat-files-drag-over", chat::scenes::drag_over),
    ("chat-files-sending", chat::scenes::sending),
    (
        "chat-send-waiting-on-move",
        chat::scenes::send_waiting_on_move,
    ),
    ("chat-refused-passing", |s| {
        chat::scenes::refusal(s, chat::scenes::Refusal::Passing)
    }),
    ("chat-refused-timed", |s| {
        chat::scenes::refusal(s, chat::scenes::Refusal::Timed)
    }),
    ("chat-refused-final", |s| {
        chat::scenes::refusal(s, chat::scenes::Refusal::Final)
    }),
    ("chat-refused-unknown", |s| {
        chat::scenes::refusal(s, chat::scenes::Refusal::Unknown)
    }),
    ("chat-refused-account", |s| {
        chat::scenes::refusal(s, chat::scenes::Refusal::Account)
    }),
    ("chat-refused-narrow", |s| {
        chat::scenes::refusal(s, chat::scenes::Refusal::Narrow)
    }),
    ("chat-refused-long", |s| {
        chat::scenes::refusal(s, chat::scenes::Refusal::Long)
    }),
    ("chat-refused-doctor", |s| {
        chat::scenes::refusal(s, chat::scenes::Refusal::Doctor)
    }),
    ("chat-refused-doctor-narrow", |s| {
        chat::scenes::refusal(s, chat::scenes::Refusal::DoctorNarrow)
    }),
    // A message Occipital didn't take, for each way that can go.
    ("chat-unsent-unreachable", |s| {
        chat::scenes::unsent(s, chat::scenes::Unsent::Unreachable)
    }),
    ("chat-unsent-busy", |s| {
        chat::scenes::unsent(s, chat::scenes::Unsent::Busy)
    }),
    ("chat-unsent-account", |s| {
        chat::scenes::unsent(s, chat::scenes::Unsent::Account)
    }),
    ("chat-unsent-refused", |s| {
        chat::scenes::unsent(s, chat::scenes::Unsent::Refused)
    }),
    ("chat-unsent-lost", |s| {
        chat::scenes::unsent(s, chat::scenes::Unsent::Lost)
    }),
    ("chat-files-sent", chat::scenes::sent),
    ("chat-local-pictures-sending", |s| {
        chat::files::local_send_scene(s, false, false)
    }),
    ("chat-local-pictures-stored", |s| {
        chat::files::local_send_scene(s, true, false)
    }),
    ("chat-other-pictures-loading", |s| {
        chat::files::local_send_scene(s, true, true)
    }),
    ("chat-waiting", chat::scenes::waiting),
    ("chat-retrying", chat::scenes::retrying),
    ("chat-spend-paused", |s| {
        chat::scenes::spend_paused(s, false)
    }),
    ("chat-spend-paused-card", |s| {
        chat::scenes::spend_paused(s, true)
    }),
    ("chat-unlocking", chat::scenes::unlocking),
    ("chat-ring-rest", |s| {
        chat::scenes::ring(s, chat::scenes::Ring::Rest)
    }),
    ("chat-ring-stretch", |s| {
        chat::scenes::ring(s, chat::scenes::Ring::Stretch)
    }),
    ("chat-ring-call", |s| {
        chat::scenes::ring(s, chat::scenes::Ring::Call)
    }),
    ("chat-ring-message", |s| {
        chat::scenes::ring(s, chat::scenes::Ring::Message)
    }),
    ("chat-ring-arrival", |s| {
        chat::scenes::ring(s, chat::scenes::Ring::Arrival)
    }),
    ("chat-ring-ask", |s| {
        chat::scenes::ring(s, chat::scenes::Ring::Ask)
    }),
    ("chat-ring-working", |s| {
        chat::scenes::ring(s, chat::scenes::Ring::Working)
    }),
    ("chat-ring-thinking", |s| {
        chat::scenes::ring(s, chat::scenes::Ring::Thinking)
    }),
    ("chat-ring-tall", |s| {
        chat::scenes::ring(s, chat::scenes::Ring::Tall)
    }),
    ("chat-ring-file", |s| {
        chat::scenes::ring(s, chat::scenes::Ring::File)
    }),
    ("chat-arrival-cards", chat::scenes::cards::all),
    ("words-flow", |s| {
        chat::scenes::cards::picture(s, chat::scenes::cards::Card::Flow)
    }),
    ("words-long", |s| {
        chat::scenes::cards::picture(s, chat::scenes::cards::Card::Long)
    }),
    ("words-message", |s| {
        chat::scenes::cards::picture(s, chat::scenes::cards::Card::Peer)
    }),
    ("words-command", |s| {
        chat::scenes::cards::picture(s, chat::scenes::cards::Card::Command)
    }),
    ("words-work-unlisted", |s| {
        chat::scenes::cards::picture(s, chat::scenes::cards::Card::MissingWork)
    }),
    ("chat-sent-pictures", |s| {
        if s.sample() {
            chat::files::scene_sent_pictures(s, false);
        }
    }),
    ("chat-composer-stop", |s| {
        chat::scenes::composer_stop(s, chat::scenes::ComposerStop::Ready)
    }),
    ("chat-composer-send", |s| {
        chat::scenes::composer_stop(s, chat::scenes::ComposerStop::Draft)
    }),
    ("chat-paired-waiting", |s| {
        chat::scenes::paired(s, chat::scenes::Paired::Waiting)
    }),
    ("chat-paired-workshop", |s| {
        chat::scenes::paired(s, chat::scenes::Paired::Workshop)
    }),
    ("focus-paired", chat::scenes::focus_paired),
    ("focus-moved-away", |s| chat::scenes::moved_away(s, false)),
    ("focus-moved-away-off", |s| {
        chat::scenes::moved_away(s, true)
    }),
    ("focus-paired-panes", chat::scenes::focus_paired_panes),
    ("chat-model-named", |s| {
        chat::scenes::model_line(s, chat::scenes::ModelLine::Named)
    }),
    ("chat-model-unnamed", |s| {
        chat::scenes::model_line(s, chat::scenes::ModelLine::Unnamed)
    }),
    ("chat-model-formed", |s| {
        chat::scenes::model_line(s, chat::scenes::ModelLine::Formed)
    }),
    ("chat-model-letter", |s| {
        chat::scenes::model_line(s, chat::scenes::ModelLine::Letter)
    }),
    ("chat-model-long", |s| {
        chat::scenes::model_line(s, chat::scenes::ModelLine::Long)
    }),
    ("chat-composer-stopping", |s| {
        chat::scenes::composer_stop(s, chat::scenes::ComposerStop::Stopping)
    }),
    ("chat-composer-failed-long", |s| {
        chat::scenes::composer_stop(s, chat::scenes::ComposerStop::FailedLong)
    }),
    ("chat-quote-one", |s| {
        chat::scenes::quoting(s, false, false, false)
    }),
    ("chat-quote-two", |s| {
        chat::scenes::quoting(s, true, false, false)
    }),
    ("chat-quote-file", |s| {
        chat::scenes::quoting(s, false, true, false)
    }),
    ("chat-quote-long", |s| {
        chat::scenes::quoting(s, false, true, true)
    }),
    ("chat-say-media", chat::scenes::say_media),
    ("chat-hand-off", chat::scenes::hand_off),
    ("chat-what-it-said", |s| {
        chat::scenes::what_it_said(s, false)
    }),
    ("chat-what-it-said-long", |s| {
        chat::scenes::what_it_said(s, true)
    }),
    ("chat-model-fallback", |s| {
        chat::scenes::model_fallback(s, chat::scenes::Fallback::Named)
    }),
    ("chat-model-fallback-ids", |s| {
        chat::scenes::model_fallback(s, chat::scenes::Fallback::Ids)
    }),
    ("chat-model-fallback-long", |s| {
        chat::scenes::model_fallback(s, chat::scenes::Fallback::Long)
    }),
    ("chat-fallback-round-plan", |s| {
        chat::scenes::fallback_round(s, chat::scenes::Round::Plan, false)
    }),
    ("chat-fallback-round", |s| {
        chat::scenes::fallback_round(s, chat::scenes::Round::Active, false)
    }),
    ("chat-fallback-round-explain", |s| {
        chat::scenes::fallback_round(s, chat::scenes::Round::Explain, false)
    }),
    ("chat-fallback-round-unknown", |s| {
        chat::scenes::fallback_round(s, chat::scenes::Round::Unknown, false)
    }),
    ("chat-fallback-round-plan-narrow", |s| {
        chat::scenes::fallback_round(s, chat::scenes::Round::Plan, true)
    }),
    ("chat-fallback-round-narrow", |s| {
        chat::scenes::fallback_round(s, chat::scenes::Round::Active, true)
    }),
    ("chat-fallback-round-explain-narrow", |s| {
        chat::scenes::fallback_round(s, chat::scenes::Round::Explain, true)
    }),
    ("chat-fallback-round-unknown-narrow", |s| {
        chat::scenes::fallback_round(s, chat::scenes::Round::Unknown, true)
    }),
    ("chat-fallback-round-long", |s| {
        chat::scenes::fallback_round(s, chat::scenes::Round::Long, true)
    }),
    ("chat-context-map-picked", |s| {
        focus_context_chat(s, crate::state::SCENE, Level::Everything, false);
    }),
    ("chat-context-map-revealed", |s| {
        focus_context_chat(s, crate::state::SCENE, Level::Everything, true);
    }),
    ("fleet", |s| s.show_page("Fleet")),
    ("blank", |s| pages::scene_add(s, "Blank")),
    ("pg-new", |s| {
        panes::commands::open_templates(s, state::SCENE)
    }),
    ("pg-rename", |s| dialog::rename_page::open(s, state::SCENE)),
    ("pg-menu", pages::scene_menu),
    ("context-rail", |s| context_rail(s, false)),
    ("context-rail-long", |s| context_rail(s, true)),
    ("rail-dnd-menu", |s| rail_dnd_scene(s, RailDndScene::Menu)),
    ("rail-dnd-times", |s| rail_dnd_scene(s, RailDndScene::Times)),
    ("rail-dnd-quiet", |s| rail_dnd_scene(s, RailDndScene::Quiet)),
    ("rail-dnd-itself", |s| {
        rail_dnd_scene(s, RailDndScene::Itself)
    }),
    ("rail-dnd-narrow", |s| {
        rail_dnd_scene(s, RailDndScene::Narrow)
    }),
    ("rail-dnd-refused", |s| {
        rail_dnd_scene(s, RailDndScene::Refused)
    }),
    ("rail-sleep-menu", rail_scenes::sleep_menu),
    ("rail-sleep-times", rail_scenes::sleep_times),
    ("rail-sleep-asleep", rail_scenes::sleep_asleep),
    ("rail-sleep-no-end", rail_scenes::sleep_no_end),
    ("rail-sleep-restart", rail_scenes::sleep_restart),
    ("rail-sleep-both", rail_scenes::sleep_both),
    ("rail-sleep-narrow", rail_scenes::sleep_narrow),
    ("rail-sleep-refused", rail_scenes::sleep_refused),
    ("rail-sleep-long", rail_scenes::sleep_long),
    ("rail-reports", rail_scenes::reports),
    ("rail-reports-folded", rail_scenes::reports_folded),
    ("rail-reports-heads", rail_scenes::reports_heads),
    ("rail-reports-deep", rail_scenes::reports_deep),
    ("rail-reports-long", rail_scenes::reports_long),
    ("chat-asleep", rail_scenes::chat_asleep),
    ("context-pane", |s| s.show_page("Focus")),
    ("context-corner", |s| pane_alone(s, Component::Empty)),
    ("context-chat", |s| {
        alone(s, 0, Some(Level::Conversation));
        let agent = s.windows.scene().focus.clone();
        let page = chat::scenes::quote_page();
        chat::scenes::give_page(s, &agent, &page, Level::Conversation);
    }),
    ("context-post", room_actions_scene),
    ("context-ask-message", |s| ask_scene(s, AskScene::Replied)),
    ("context-ask-selection", |s| ask_scene(s, AskScene::Replied)),
    ("pg-closed", pages::scene_closed),
    ("pg-eight", pages::scene_eight),
    ("pg-long", pages::scene_long),
    ("commands", |s| panes::commands::open(s, state::SCENE)),
    ("commands-doctor", |s| {
        panes::commands::open(s, crate::state::SCENE);
        panes::commands::scene_query(s, "doctor");
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-checking", |s| {
        dialog::doctor::scenes::show(s, "doctor-checking")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-found", |s| {
        dialog::doctor::scenes::show(s, "doctor-found")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-explains", |s| {
        dialog::doctor::scenes::show(s, "doctor-explains")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-healthy", |s| {
        dialog::doctor::scenes::show(s, "doctor-healthy")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-daemon-down", |s| {
        dialog::doctor::scenes::show(s, "doctor-daemon-down")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-no-checks", |s| {
        dialog::doctor::scenes::show(s, "doctor-no-checks")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-repeated", |s| {
        dialog::doctor::scenes::show(s, "doctor-repeated")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-refused", |s| {
        dialog::doctor::scenes::show(s, "doctor-refused")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-older-ck", |s| {
        dialog::doctor::scenes::show(s, "doctor-older-ck")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-no-ck", |s| {
        dialog::doctor::scenes::show(s, "doctor-no-ck")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-cant-start", |s| {
        dialog::doctor::scenes::show(s, "doctor-cant-start")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-stopped", |s| {
        dialog::doctor::scenes::show(s, "doctor-stopped")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-fine-open", |s| {
        dialog::doctor::scenes::show(s, "doctor-fine-open")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-long", |s| {
        dialog::doctor::scenes::show(s, "doctor-long")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-fix-steps", |s| {
        dialog::doctor::scenes::show(s, "doctor-fix-steps")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-fix-steps-risky", |s| {
        dialog::doctor::scenes::show(s, "doctor-fix-steps-risky")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-fix-waiting", |s| {
        dialog::doctor::scenes::show(s, "doctor-fix-waiting")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-fix-applying", |s| {
        dialog::doctor::scenes::show(s, "doctor-fix-applying")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-fix-fixed", |s| {
        dialog::doctor::scenes::show(s, "doctor-fix-fixed")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-fix-changed", |s| {
        dialog::doctor::scenes::show(s, "doctor-fix-changed")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-fix-still-there", |s| {
        dialog::doctor::scenes::show(s, "doctor-fix-still-there")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-fix-declined", |s| {
        dialog::doctor::scenes::show(s, "doctor-fix-declined")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-fix-cancelled", |s| {
        dialog::doctor::scenes::show(s, "doctor-fix-cancelled")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-fix-gone", |s| {
        dialog::doctor::scenes::show(s, "doctor-fix-gone")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-fix-stopped", |s| {
        dialog::doctor::scenes::show(s, "doctor-fix-stopped")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-fix-back", |s| {
        dialog::doctor::scenes::show(s, "doctor-fix-back")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-talk-setup", |s| {
        dialog::doctor::talk_scenes::show(s, "doctor-talk-setup")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-talk-setting-up", |s| {
        dialog::doctor::talk_scenes::show(s, "doctor-talk-setting-up")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-talk-signin", |s| {
        dialog::doctor::talk_scenes::show(s, "doctor-talk-signin")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-talk-signin-refused", |s| {
        dialog::doctor::talk_scenes::show(s, "doctor-talk-signin-refused")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-talk-consent", |s| {
        dialog::doctor::talk_scenes::show(s, "doctor-talk-consent")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-talk-declined", |s| {
        dialog::doctor::talk_scenes::show(s, "doctor-talk-declined")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-talk-ready", |s| {
        dialog::doctor::talk_scenes::show(s, "doctor-talk-ready")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-talk-answering", |s| {
        dialog::doctor::talk_scenes::show(s, "doctor-talk-answering")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-talk-confirming", |s| {
        dialog::doctor::talk_scenes::show(s, "doctor-talk-confirming")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-talk-answered", |s| {
        dialog::doctor::talk_scenes::show(s, "doctor-talk-answered")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-talk-stopped", |s| {
        dialog::doctor::talk_scenes::show(s, "doctor-talk-stopped")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-talk-error", |s| {
        dialog::doctor::talk_scenes::show(s, "doctor-talk-error")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-talk-signin-again", |s| {
        dialog::doctor::talk_scenes::show(s, "doctor-talk-signin-again")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-talk-ended", |s| {
        dialog::doctor::talk_scenes::show(s, "doctor-talk-ended")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-talk-long", |s| {
        dialog::doctor::talk_scenes::show(s, "doctor-talk-long")
    }),
    #[cfg(any(feature = "tooling", test))]
    ("doctor-talk-small", |s| {
        dialog::doctor::talk_scenes::show(s, "doctor-talk-small")
    }),
    ("subconscious-connecting", module_health::scenes::connecting),
    (
        "subconscious-unavailable",
        module_health::scenes::unavailable,
    ),
    ("no-link-doctor", module_health::scenes::unavailable),
    ("welcome-at-start", |s| {
        module_health::scenes::hinted(s, alfonso_core::stack::Here::NotSetUp)
    }),
    ("welcome-at-start-no-ck", |s| {
        module_health::scenes::hinted(s, alfonso_core::stack::Here::NotInstalled)
    }),
    ("not-recognised-untrusted", module_health::scenes::untrusted),
    (
        "not-recognised-long-path",
        module_health::scenes::untrusted_long_path,
    ),
    ("not-recognised-installed", module_health::scenes::installed),
    ("not-recognised-unchecked", module_health::scenes::unchecked),
    (
        "not-recognised-no-build",
        module_health::scenes::unchecked_without_build,
    ),
    ("commands-typed", |s| {
        let name = s
            .model
            .by_need()
            .first()
            .map_or_else(String::new, |a| a.name.to_lowercase());
        panes::commands::open(s, crate::state::SCENE);
        panes::commands::scene_query(s, &name);
    }),
    ("commands-view", |s| commands_view_scene(s, 0)),
    ("commands-view-down", |s| commands_view_scene(s, 3)),
    ("commands-ask", commands_ask_scene),
    ("commands-empty", |s| {
        panes::commands::open(s, crate::state::SCENE);
        panes::commands::scene_query(s, "unmatched-zebra");
    }),
    ("workspace-picker", |s| {
        workspace_scene(s);
        rail::panel::scene_filter(s);
    }),
    ("notices", |s| {
        notices_panel::scene(s, notices_panel::Scene::Rest)
    }),
    ("notices-open", |s| {
        notices_panel::scene(s, notices_panel::Scene::Open)
    }),
    ("notices-mutes", |s| {
        notices_panel::scene(s, notices_panel::Scene::Mutes)
    }),
    ("notices-unread", |s| {
        notices_panel::scene(s, notices_panel::Scene::Unread)
    }),
    // Each place, as the rail or its button opens it.
    ("rooms", |s| s.show_view_keyed("Rooms")),
    ("room-dialog-middle", dialog::room::scenes::middle),
    ("room-dialog-newest", dialog::room::scenes::newest),
    ("room-dialog-earlier", dialog::room::scenes::earlier),
    ("room-dialog-locked", dialog::room::scenes::locked),
    ("room-dialog-over-rooms", dialog::room::scenes::over_rooms),
    ("room-dialog-unavailable", dialog::room::scenes::unavailable),
    ("room-dialog-fallback", dialog::room::scenes::fallback),
    ("room-dialog-long", dialog::room::scenes::long_words),
    ("room-dialog-long-reason", dialog::room::scenes::long_reason),
    ("status-room", |s| {
        s.show_view_keyed("Rooms");
        status_focus(s, |c| c == Component::Room);
    }),
    ("rooms-live", |s| {
        live_room_posts_readings(s);
        s.show_view_keyed("Rooms");
    }),
    ("room-link-reached", |s| {
        live_room_posts_readings(s);
        s.show_view_keyed("Rooms");
        status_focus(s, |c| c == Component::Room);
        if let Some(pane) = *s.windows.scene().status_scene_focus {
            panes::room_posts::link_scene(s, pane);
        }
    }),
    ("room-post-id-links", |s| {
        live_room_posts_readings(s);
        s.show_view_keyed("Rooms");
        status_focus(s, |c| c == Component::Room);
        panes::room_posts::id_links_scene(s);
    }),
    ("room-menu", |s| {
        room_actions_scene(s);
        let pane = s
            .windows
            .scene()
            .view
            .root
            .panes()
            .into_iter()
            .find(|&(_, part)| part == Component::Room)
            .unwrap()
            .0;
        let room = s.data.rooms.rows[s.windows.scene().panes.room_list.held().unwrap()].clone();
        panes::room_posts::actions::open(s, crate::state::SCENE, pane, &room, false);
    }),
    ("room-menu-key", |s| {
        room_actions_scene(s);
        status_focus(s, |c| c == Component::Room);
    }),
    ("room-adjourn", |s| {
        room_actions_scene(s);
        let room = s.data.rooms.rows[s.windows.scene().panes.room_list.held().unwrap()].clone();
        panes::room_posts::actions::ask_adjourn(s, crate::state::SCENE, &room.id, &room.title);
    }),
    ("room-member-proposed", |s| {
        room_actions_scene(s);
        alfonso_core::panes::rooms::propose_invitee(s.sample_picked_room_feed(), "Finch");
    }),
    ("room-new", |s| {
        room_actions_scene(s);
        dialog::new_room::open(s, crate::state::SCENE);
    }),
    ("room-new-filled", |s| {
        room_actions_scene(s);
        dialog::new_room::scene(s, "Friday rehearsal", None);
    }),
    ("room-new-refused", |s| {
        room_actions_scene(s);
        dialog::new_room::scene(
            s,
            "Friday rehearsal for everyone working on the neighbourhood page and anyone who is helping arrange next week's rehearsal at the new hall",
            Some("A room title can be at most 120 characters."),
        );
    }),
    ("room-actions-long", |s| {
        room_actions_scene(s);
        let room = s
            .data
            .rooms
            .rows
            .get_mut(s.windows.scene().panes.room_list.held().unwrap())
            .unwrap();
        room.title =
            "The extraordinarily long title of a rehearsal room for the whole neighbourhood".into();
        let members = &mut s
            .sample_picked_room_feed()
            .read
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .members;
        if let Some(member) = members
            .iter_mut()
            .find(|member| member.identity.harness != "ck-operator")
        {
            member.name =
                "A remarkably long member name from the neighbourhood across the river".into();
        }
        alfonso_core::panes::rooms::propose_invitee(
            s.sample_picked_room_feed(),
            "A very patient Fonso with an unusually descriptive name",
        );
        if let Some(agent) = s.model.agents.first_mut() {
            agent.name =
                "A capable Fonso with an exceptionally lengthy name for the seating list".into();
        }
        dialog::new_room::scene(
            s,
            "This title is long enough to travel from one edge of the form to the other and beyond it",
            Some(
                "The room could not be made because this computer could no longer reach the Fonsos that were asked to join it.",
            ),
        );
    }),
    ("room-mentions", |s| {
        room_composer_scene(s, Some("Can @ju"), &[], "", false)
    }),
    ("room-mentions-outside", |s| {
        room_composer_scene(s, Some("Could @Junc"), &[], "", false)
    }),
    ("room-mentions-guest", |s| {
        room_composer_scene(s, None, &[], "", false);
        let read = s
            .sample_picked_room_feed()
            .read
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap();
        let mut guest = read.members[0].clone();
        guest.identity.session = "guest-jules".into();
        guest.name = "Jules".into();
        guest.agent = None;
        read.members.push(guest);
        let pane = s
            .windows
            .scene()
            .view
            .root
            .panes()
            .into_iter()
            .find(|&(_, component)| component == Component::Room)
            .expect("the Room pane")
            .0;
        let room = s.picked_room_feed(state::SCENE).room.clone().unwrap();
        composer_mentions::scene(
            s,
            composer_mentions::BoxAt::Room { pane, room },
            Some("Can @ju"),
        );
    }),
    ("chat-mentions", |s| chat_mention_scene(s, "@ju")),
    // A name nobody has: the list stays, says so, and offers nothing.
    ("chat-mentions-none", |s| chat_mention_scene(s, "Ask @jux")),
    ("chat-slash", |s| {
        dialog::command_sheet::scenes::draw(s, dialog::command_sheet::scenes::Scene::Slash)
    }),
    ("chat-slash-narrowed", |s| {
        dialog::command_sheet::scenes::draw(s, dialog::command_sheet::scenes::Scene::Narrowed)
    }),
    ("chat-slash-argument", |s| {
        dialog::command_sheet::scenes::draw(s, dialog::command_sheet::scenes::Scene::SlashArgument)
    }),
    ("chat-command-prefilled", |s| {
        dialog::command_sheet::scenes::draw(s, dialog::command_sheet::scenes::Scene::Prefilled)
    }),
    ("chat-command-read", |s| {
        dialog::command_sheet::scenes::draw(s, dialog::command_sheet::scenes::Scene::ReadOnly)
    }),
    ("chat-command-aft", |s| {
        dialog::command_sheet::scenes::draw(s, dialog::command_sheet::scenes::Scene::Aft)
    }),
    ("chat-command-setting", |s| {
        dialog::command_sheet::scenes::draw(s, dialog::command_sheet::scenes::Scene::Setting)
    }),
    ("chat-command-hold", |s| {
        dialog::command_sheet::scenes::draw(s, dialog::command_sheet::scenes::Scene::Hold)
    }),
    ("chat-command-holding", |s| {
        dialog::command_sheet::scenes::draw(s, dialog::command_sheet::scenes::Scene::Holding)
    }),
    ("chat-command-answered", |s| {
        dialog::command_sheet::scenes::draw(s, dialog::command_sheet::scenes::Scene::Answered)
    }),
    ("chat-command-refused", |s| {
        dialog::command_sheet::scenes::draw(s, dialog::command_sheet::scenes::Scene::Refused)
    }),
    ("chat-command-unavailable", |s| {
        dialog::command_sheet::scenes::draw(s, dialog::command_sheet::scenes::Scene::Unavailable)
    }),
    ("chat-command-palette", |s| {
        dialog::command_sheet::scenes::draw(s, dialog::command_sheet::scenes::Scene::Palette)
    }),
    ("chat-command-palette-typed", |s| {
        dialog::command_sheet::scenes::draw(s, dialog::command_sheet::scenes::Scene::PaletteTyped)
    }),
    ("chat-command-long", |s| {
        dialog::command_sheet::scenes::draw(s, dialog::command_sheet::scenes::Scene::Long)
    }),
    ("room-quote", room_quote_scene),
    // The pointer on the first post: its bar of Agree and More shows. Drawn
    // with script/input/room-agree-hover.json, which puts the pointer there.
    ("room-agree-hover", room_quote_scene),
    // The person and another member agreed with the first post.
    ("room-agreed", room_agreed_scene),
    // Prefrontal refused an agreement whose number names no post.
    ("room-agree-refused", |s| {
        room_quote_scene(s);
        let room = s
            .windows
            .scene()
            .panes
            .room_list
            .held()
            .unwrap()
            .to_string();
        s.data.sample_room_feed(&room).0.unsignalled =
            Some(alfonso_core::wire::rooms::NOT_A_POST.into());
    }),
    ("room-two-quotes", |s| {
        room_composer_scene(
            s,
            None,
            &[
                (
                    "I checked both routes:",
                    "The blue trail is open again. Please stay on the marked path.",
                ),
                (
                    "The second note has a different date:",
                    "The footbridge is closed until the new boards are fitted and checked.",
                ),
            ],
            "Which route should we mark on the map?",
            false,
        )
    }),
    ("room-mentions-long", |s| {
        room_composer_scene(
            s,
            Some("@ju"),
            &[(
                "",
                "The supracustomcartographysynchronizationproject needs a new name, a shorter reason for the detour, and room for its long words without hiding the removal button.",
            )],
            "",
            true,
        )
    }),
    ("run-chart", |s| panes::run_chart::scene::show(s, "open")),
    ("run-chart-picked", |s| {
        panes::run_chart::scene::show(s, "session")
    }),
    ("run-chart-zoom", |s| {
        panes::run_chart::scene::show(s, "zoom")
    }),
    ("run-chart-facts", |s| {
        panes::run_chart::scene::show(s, "facts")
    }),
    ("run-chart-long", |s| {
        panes::run_chart::scene::show(s, "long")
    }),
    ("artifacts", |s| s.show_view_keyed("Artifacts")),
    // The place's list read from pinned replies, with no connection to
    // Subconscious.
    ("artifacts-live", |s| {
        live_place_readings(s);
        s.show_view_keyed("Artifacts");
    }),
    // The place's reader on each kind of row, read from pinned replies
    // with no connection to Subconscious (`live_reader_readings` says what
    // is made up).
    ("reader-empty", reader_empty_scene),
    ("reader-markdown", |s| reader_scene(s, "art_scene_document")),
    ("reader-picture", |s| {
        reader_scene(s, "art_0000000000000004")
    }),
    ("reader-link", |s| reader_scene(s, "art_0000000000000003")),
    ("reader-unshowable", |s| {
        reader_scene(s, "art_0000000000000005")
    }),
    ("reader-review", |s| reader_scene(s, "rv_documents_newer")),
    ("artifact-review-notes", artifact_scenes::notes),
    ("artifact-review-reply", artifact_scenes::reply),
    ("artifact-review-reason", artifact_scenes::reason),
    ("artifact-review-done", artifact_scenes::done),
    ("artifact-filtered", artifact_scenes::filtered),
    ("artifact-review-unseen", artifact_scenes::unseen),
    ("artifact-review-long", artifact_scenes::long),
    ("artifact-filter-long", artifact_scenes::long_filter),
    ("artifacts-questions", artifact_scenes::questions),
    ("reader-page-long", artifact_scenes::page_long),
    // The Focus page's Artifacts, and the reader opened from them over it.
    ("artifacts-focus-picked", artifact_scenes::focus_picked),
    ("artifact-dialog-picture", artifact_scenes::reading_picture),
    (
        "artifact-dialog-markdown",
        artifact_scenes::reading_markdown,
    ),
    ("artifact-dialog-long", artifact_scenes::reading_long),
    ("review-send-writing", panes::reader::scenes::writing),
    ("review-send-drafts", panes::reader::scenes::drafts),
    ("review-send-refused", panes::reader::scenes::refused),
    ("review-send-sent", panes::reader::scenes::sent),
    ("reader-review-diff", |s| {
        reader_scene(s, "rv_documents_diff")
    }),
    ("reader-review-diff-not-kept", reader_files_not_kept),
    ("flows", |s| s.show_view_keyed("Flows")),
    ("flows-live", |s| {
        live_flows_readings(s);
        s.show_view_keyed("Flows");
    }),
    ("computers", |s| s.show_view_keyed("Computers")),
    ("projects-project", |s| panes::projects::scene(s, "project")),
    ("projects-workspace", |s| {
        panes::projects::scene(s, "workspace")
    }),
    ("projects-search", |s| panes::projects::scene(s, "search")),
    ("projects-unapproved", |s| {
        panes::projects::scene(s, "unapproved")
    }),
    ("projects-adding", |s| panes::projects::scene(s, "adding")),
    ("projects-adding-workspace", |s| {
        panes::projects::scene(s, "adding-workspace")
    }),
    ("projects-more", |s| panes::projects::scene(s, "more")),
    ("projects-more-long", |s| {
        panes::projects::scene(s, "more-long")
    }),
    ("projects-renaming", |s| {
        panes::projects::scene(s, "renaming")
    }),
    ("projects-renaming-long", |s| {
        panes::projects::scene(s, "renaming-long")
    }),
    ("projects-folder-menu", |s| {
        panes::projects::scene(s, "folder-menu")
    }),
    ("projects-none", |s| panes::projects::scene(s, "none")),
    ("projects-move-refused", |s| {
        panes::projects::scene(s, "move-refused")
    }),
    ("projects-narrow", |s| panes::projects::scene(s, "narrow")),
    ("projects-long", |s| panes::projects::scene(s, "long")),
    ("projects-refused", |s| panes::projects::scene(s, "refused")),
    ("projects-removal-unanswered-one", |s| {
        panes::projects::removal_stop(s, "one")
    }),
    ("projects-removal-unanswered-two", |s| {
        panes::projects::removal_stop(s, "two")
    }),
    ("projects-removal-service-refused", |s| {
        panes::projects::removal_stop(s, "refused")
    }),
    ("projects-many", |s| panes::projects::scene(s, "many")),
    ("projects-cards", |s| panes::projects::scene(s, "cards")),
    ("projects-cards-search", |s| {
        panes::projects::scene(s, "cards-ck")
    }),
    ("magic-context-memories", |s| {
        source::magic_context::scene(s, "story-memories")
    }),
    ("magic-context-opened", |s| {
        source::magic_context::scene(s, "story-opened")
    }),
    ("magic-context-changed", |s| {
        source::magic_context::scene(s, "story-changed")
    }),
    ("magic-context-changed-all", |s| {
        source::magic_context::scene(s, "story-changed-all")
    }),
    ("magic-context-changed-long", |s| {
        source::magic_context::scene(s, "story-changed-long")
    }),
    ("magic-context-switch", |s| {
        source::magic_context::scene(s, "story-switch")
    }),
    ("magic-context-selected", |s| {
        source::magic_context::scene(s, "selected")
    }),
    ("magic-context-you", |s| {
        source::magic_context::scene(s, "story-you")
    }),
    ("magic-context-dreamer", |s| {
        source::magic_context::scene(s, "dreamer")
    }),
    ("magic-context-run", |s| {
        source::magic_context::scene(s, "run")
    }),
    ("magic-context-dreamer-idle", |s| {
        source::magic_context::scene(s, "story-dreamer-idle")
    }),
    ("magic-context-panes", |s| {
        let source = s.model.source;
        if let Some((agent, _)) = context_map_recording(s) {
            s.chat_pick(s.windows.first_id(), &agent, Level::Conversation);
        }
        s.model.source = source;
        source::magic_context::scene(s, "panes");
    }),
    ("computers-unpaired", panes::computers::unpaired_scene),
    ("computers-live", |s| {
        live_device_approval_readings(s);
        live_permission_readings(s);
        live_computers_readings(s);
        s.show_view_keyed("Computers");
    }),
    ("computers-rest", |s| {
        panes::computers::storyboard(s, panes::computers::Storyboard::Rest)
    }),
    ("computers-opened", |s| {
        panes::computers::storyboard(s, panes::computers::Storyboard::Opened)
    }),
    ("computers-self", |s| {
        panes::computers::storyboard(s, panes::computers::Storyboard::ThisComputer)
    }),
    ("computers-joined", |s| {
        panes::computers::storyboard(s, panes::computers::Storyboard::Joined)
    }),
    ("computers-narrow", |s| {
        panes::computers::storyboard(s, panes::computers::Storyboard::Narrow)
    }),
    ("usage", |s| s.show_view_keyed("Usage")),
    ("usage-live", |s| {
        live_quota_readings(s);
        s.show_view_keyed("Usage");
    }),
    ("usage-unmetered", panes::quotas::unmetered_scene),
    ("analytics", |s| s.show_view_keyed("Analytics")),
    ("needs", |s| s.show_view_keyed(views::NEEDS_PLACE)),
    ("place", |s| {
        let place = s
            .views()
            .iter()
            .find(|view| view.reach() == Some(Reach::Rail));
        s.show_view(&place.unwrap_or(&s.views()[0]).id.clone());
    }),
    // The chat of the Alfonso in focus at each level of detail.
    ("chat-not-readable", chat::scenes::not_readable),
    ("chat-conversation", |s| at_level(s, Level::Conversation)),
    ("chat-activity", |s| at_level(s, Level::Activity)),
    ("chat-work", |s| at_level(s, Level::Work)),
    ("chat-everything", |s| at_level(s, Level::Everything)),
    ("chat-marks-everything", |s| {
        chat::scenes::marks_scene(s, Level::Everything)
    }),
    ("chat-marks-work", |s| {
        chat::scenes::marks_scene(s, Level::Work)
    }),
    ("chat-marks-activity", |s| {
        chat::scenes::marks_scene(s, Level::Activity)
    }),
    ("chat-marks-not-sent", |s| {
        chat::scenes::not_sent_scene(s, Level::Everything)
    }),
    ("chat-detail-closed", |s| chat::scenes::detail(s, 0)),
    ("chat-detail-open", |s| chat::scenes::detail(s, 1)),
    ("chat-detail-advanced", |s| chat::scenes::detail(s, 2)),
    ("chat-detail-changed", |s| chat::scenes::detail(s, 3)),
    ("chat-detail-narrow", |s| chat::scenes::detail(s, 4)),
    ("chat-detail-two-panes", |s| chat::scenes::detail(s, 5)),
    ("chat-detail-long", |s| chat::scenes::detail(s, 6)),
    // One chat pane alone beside the collapsed rail: in a window 838 points wide the
    // pane is 760. First the built-in sample's whole chat at each level, then each of
    // its other chats.
    ("alone-conversation", |s| {
        alone(s, 0, Some(Level::Conversation))
    }),
    ("alone-activity", |s| alone(s, 0, Some(Level::Activity))),
    ("alone-work", |s| alone(s, 0, Some(Level::Work))),
    ("alone-everything", |s| alone(s, 0, Some(Level::Everything))),
    ("alone-arrivals", |s| alone(s, 1, None)),
    ("alone-asks", |s| alone(s, 2, None)),
    ("ask-thread-card", |s| ask_thread_scene(s, false)),
    ("alone-endings", |s| alone(s, 3, None)),
    ("alone-marks", |s| alone(s, 4, None)),
    ("alone-quotes", |s| alone(s, 5, None)),
    // The person's messages that their chat doesn't hold, one for each way
    // such a message can stand.
    ("alone-sent", |s| {
        alone(s, 0, Some(Level::Conversation));
        chat::scenes::sent_states(s);
    }),
    // Show one pane of the first Alfonso beside the collapsed rail. For
    // example: `script/try.sh 460x900 pane-board`.
    ("pane-board", |s| pane_alone(s, Component::Board)),
    ("pane-asks", |s| pane_alone(s, Component::Asks)),
    ("pane-work", |s| pane_alone(s, Component::Work)),
    ("wdlg-details", |s| dialog::work::scene::show(s, "details")),
    ("wdlg-addressee", dialog::work::scene::addressee),
    ("wdlg-worker-ask", dialog::work::scene::worker_ask),
    ("wdlg-details-unlocking", |s| {
        dialog::work::scene::show(s, "unlocking")
    }),
    ("wdlg-steps", |s| dialog::work::scene::show(s, "steps")),
    ("wdlg-steps-preview", dialog::work::scene::steps_preview),
    ("wdlg-no-side", |s| dialog::work::scene::show(s, "closed")),
    ("wdlg-tasks", |s| dialog::work::scene::show(s, "tasks")),
    ("wdlg-task-retries", dialog::work::scene::retries),
    ("wdlg-long", |s| dialog::work::scene::show(s, "long")),
    ("wdlg-context-tools", |s| {
        use alfonso_core::context_parts::Row;
        dialog::work::scene::context_part(s, Row::ToolDefinitions, false);
    }),
    ("wdlg-context-prompt", |s| {
        use alfonso_core::context_parts::Row;
        dialog::work::scene::context_part(s, Row::SystemPrompt, false);
    }),
    ("wdlg-context-long", |s| {
        use alfonso_core::context_parts::Row;
        dialog::work::scene::context_part(s, Row::ToolDefinitions, true);
    }),
    ("wdlg-tasks-long", |s| {
        dialog::work::scene::show(s, "tasks-long")
    }),
    ("pane-timeline", |s| pane_alone(s, Component::Timeline)),
    ("pane-cache", |s| pane_alone(s, Component::Cache)),
    // The cache chart with a context window and a reduce threshold known,
    // from Magic Context's recorded replies in
    // `fixtures/mc-app-read-samples-v18/`.
    ("pane-cache-window", |s| {
        if let Some(agent) = live_context_readings(s) {
            s.show_pane_alone(agent, Component::Cache);
        }
    }),
    ("pane-context", |s| pane_alone(s, Component::Context)),
    ("pane-alfonso", |s| pane_alone(s, Component::Alfonso)),
    ("pane-breakdown", |s| pane_alone(s, Component::Breakdown)),
    ("pane-step_log", |s| pane_alone(s, Component::StepLog)),
    ("pane-context_map", |s| pane_alone(s, Component::ContextMap)),
    ("pane-artifacts", |s| pane_alone(s, Component::Artifacts)),
    ("pane-needs", |s| pane_alone(s, Component::Needs)),
    ("pane-needs-live", live_needs_scene),
    ("notifications-off", |s| {
        if s.sample() {
            s.show_view_keyed(views::NEEDS_PLACE);
            *s.notifications_off = true;
        }
    }),
    // The ask dialog over the Needs place, on pinned asks, with no
    // connection: an ordinary ask with options, a form, an ask with files,
    // photos and a thread, one whose thread has the agent's replies, and a
    // closed ask with its whole read.
    ("askdlg-plain", |s| ask_scene(s, AskScene::Plain)),
    ("ask-photos-pictures", |s| {
        ask_photos::thread_photos(s, ask_photos::ThreadPhotos::Pictures)
    }),
    ("ask-photos-waiting", |s| {
        ask_photos::thread_photos(s, ask_photos::ThreadPhotos::Waiting)
    }),
    ("ask-photos-mixed", |s| {
        ask_photos::thread_photos(s, ask_photos::ThreadPhotos::Mixed)
    }),
    ("ask-photos-sending", |s| {
        ask_photos::thread_photos(s, ask_photos::ThreadPhotos::Sending)
    }),
    ("ask-photos-closed", |s| {
        ask_photos::thread_photos(s, ask_photos::ThreadPhotos::Closed)
    }),
    ("ask-photos-long-names", |s| {
        ask_photos::thread_photos(s, ask_photos::ThreadPhotos::LongNames)
    }),
    ("askdlg-form", |s| ask_scene(s, AskScene::Form)),
    ("askdlg-form-earlier", ask_photos::form_after_a_round),
    ("askdlg-files", |s| ask_scene(s, AskScene::Files)),
    ("askdlg-replied", |s| ask_scene(s, AskScene::Replied)),
    ("ask-thread-place", |s| ask_thread_scene(s, true)),
    ("askdlg-closed", |s| ask_scene(s, AskScene::Closed)),
    ("ask-open-one", |s| {
        ask_photos::conversation(s, false, false)
    }),
    ("ask-open-two", |s| ask_photos::conversation(s, true, false)),
    ("ask-open-one-top", |s| {
        ask_photos::conversation(s, false, true)
    }),
    ("ask-open-two-top", |s| {
        ask_photos::conversation(s, true, true)
    }),
    ("ask-open-overflow", ask_photos::overflow),
    ("ask-strip-wide", |s| {
        ask_photos::chip_strip(s, 1400., false)
    }),
    ("ask-strip-narrow", |s| {
        ask_photos::chip_strip(s, alfonso_core::panes::ask_dialog::NARROWEST, false)
    }),
    ("ask-strip-form", |s| ask_photos::chip_strip(s, 1400., true)),
    ("room-newest-sample", room_newest_sample),
    ("room-earlier-failed", room_earlier_failed),
    ("ask-open-closed", |s| ask_photos::closed_thread(s, true)),
    ("ask-open-closed-top", |s| {
        ask_photos::closed_thread(s, false)
    }),
    ("ask-open-approval", ask_photos::approval_explanation),
    // The same dialog as an answer goes: an option readied by a first
    // press, an answer kept after it got no reply, a form whose answers
    // Prefrontal turned away for one question, and an ask that turned out
    // to be over.
    ("askdlg-readied", |s| {
        ask_scene(s, AskScene::Plain);
        crate::panes::ask_dialog::picture_readied(s, crate::state::SCENE, 0);
    }),
    // Options long enough to wrap, the second readied and then the
    // recommended one: readying must not re-wrap an option's words.
    ("askdlg-long-options", |s| ask_long_options_scene(s, None)),
    ("askdlg-readied-long", |s| {
        ask_long_options_scene(s, Some(1))
    }),
    ("askdlg-readied-long-recommended", |s| {
        ask_long_options_scene(s, Some(0))
    }),
    ("askdlg-kept", |s| {
        let lost = Refused {
            maybe_sent: true,
            ..Refused::new("The send stopped: the link to CortexKit dropped")
        };
        ask_reply_scene(s, AskScene::Plain, Some("Ship it on Friday"), Err(lost));
    }),
    ("askdlg-marked", |s| {
        let refused = Refused {
            answered: true,
            questions: vec![(
                "retry_window".into(),
                "The number is outside the allowed range.".into(),
            )],
            ..Refused::new("Some answers can\u{2019}t be sent. Fix the ones marked above.")
        };
        ask_reply_scene(s, AskScene::Form, None, Err(refused));
    }),
    ("askdlg-over", |s| {
        let over = Refused {
            closed: true,
            answered: true,
            ..Refused::new("This ask is already answered.")
        };
        ask_reply_scene(s, AskScene::Plain, None, Err(over));
    }),
    ("approval-spend", |s| spend_card_scene(s, false)),
    ("approval-spend-overall", |s| spend_card_scene(s, true)),
    ("approval-open", |s| {
        approval_scene(s, ApprovalScene::Ordinary)
    }),
    ("approval-danger", |s| {
        approval_scene(s, ApprovalScene::Danger);
        crate::panes::ask_dialog::picture_approval(s, crate::state::SCENE, true, false);
        crate::panes::ask_dialog::picture_approval_folds(s, crate::state::SCENE, false, false);
    }),
    ("approval-readied", |s| {
        approval_scene(s, ApprovalScene::Ordinary);
        crate::panes::ask_dialog::picture_readied(s, crate::state::SCENE, 0);
    }),
    ("approval-kept", |s| {
        approval_scene(s, ApprovalScene::Ordinary);
        crate::panes::ask_dialog::picture_approval(s, crate::state::SCENE, false, true);
    }),
    ("approval-typed", |s| {
        approval_scene(s, ApprovalScene::Typed)
    }),
    ("approval-vault", |s| {
        approval_scene(s, ApprovalScene::Vault)
    }),
    ("approval-vault-batch", |s| {
        approval_scene(s, ApprovalScene::VaultBatch);
        crate::panes::ask_dialog::picture_vault(s, crate::state::SCENE, Some(1), false);
    }),
    ("approval-vault-kept", |s| {
        approval_scene(s, ApprovalScene::Vault);
        crate::panes::ask_dialog::picture_vault(s, crate::state::SCENE, None, true);
    }),
    ("approval-long", |s| approval_scene(s, ApprovalScene::Long)),
    ("approval-flow", |s| approval_scene(s, ApprovalScene::Flow)),
    ("approval-flow-details", |s| {
        approval_scene(s, ApprovalScene::Flow);
        crate::panes::ask_dialog::picture_approval_folds(s, crate::state::SCENE, true, true);
    }),
    ("approval-flow-readied", |s| {
        approval_scene(s, ApprovalScene::Flow);
        crate::panes::ask_dialog::picture_readied(s, crate::state::SCENE, 0);
    }),
    ("approval-flow-sending", |s| {
        approval_scene(s, ApprovalScene::Flow);
        crate::panes::ask_dialog::picture_approval_sending(s, crate::state::SCENE);
    }),
    ("approval-flow-update", |s| {
        approval_scene(s, ApprovalScene::FlowUpdate)
    }),
    ("approval-vault-mixed", |s| {
        let id = approval_sample(s, ApprovalScene::VaultBatch);
        if let Some(vault) = s
            .model
            .asks
            .iter_mut()
            .find(|ask| ask.id == id)
            .and_then(|ask| ask.vault.as_mut())
        {
            vault.items[1].expires_at = vault.items[0].expires_at - 30_000;
        }
        crate::panes::ask_dialog::open(
            s,
            crate::dialog::one_holder::By::Itself(s.windows.first_id()),
            &id,
        );
        crate::panes::ask_dialog::vault_access_scenes::picture_confirming_home(s);
    }),
    ("fleet-needs-live", |s| {
        live_needs_readings(s);
        s.show_page("Fleet");
    }),
    ("pane-fleet", |s| pane_alone(s, Component::Fleet)),
    ("pane-fleet-live", live_fleet_scene),
    ("pane-room_list", |s| pane_alone(s, Component::RoomList)),
    ("pane-room_list-live", |s| {
        live_rooms_readings(s);
        pane_alone(s, Component::RoomList);
    }),
    ("pane-room_members", |s| {
        pane_alone(s, Component::RoomMembers)
    }),
    ("pane-room_members-live", |s| {
        live_rooms_readings(s);
        pane_alone(s, Component::RoomMembers);
    }),
    ("pane-room_members-narrow", |s| {
        narrow_members_scene(s, 170.)
    }),
    ("pane-room_members-250", |s| narrow_members_scene(s, 250.)),
    ("pane-quotas", |s| pane_alone(s, Component::Quotas)),
    ("pane-quotas-live", live_quotas_scene),
    ("quota-reset-held", place_write_scenes::held),
    ("quota-reset-sent", place_write_scenes::resetting),
    ("quota-reset-settled", place_write_scenes::settled),
    ("quota-reset-failed", place_write_scenes::reset_failed),
    ("quota-reset-long", place_write_scenes::quota_long),
    // The Flows place's list stands outside any Alfonso's group; in a group
    // the pane shows that Alfonso's flows, which the flows-group scenes draw.
    ("pane-flows", |s| pane_outside(s, Component::Flows)),
    ("pane-flows-live", |s| {
        live_flows_readings(s);
        s.data.flows.picked = None;
        pane_outside(s, Component::Flows);
    }),
    ("pane-flow_details", |s| {
        pane_alone(s, Component::FlowDetails)
    }),
    ("pane-flow_details-live", |s| {
        live_flows_readings(s);
        pane_alone(s, Component::FlowDetails);
    }),
    ("flow-uninstall-readied", place_write_scenes::readied),
    ("flow-uninstall-sent", place_write_scenes::uninstalling),
    (
        "flow-uninstall-failed",
        place_write_scenes::uninstall_failed,
    ),
    ("flow-uninstall-long", place_write_scenes::flow_long),
    ("flow-toggle-running", place_write_scenes::running),
    ("flow-toggle-paused", place_write_scenes::paused),
    ("flow-toggle-resuming", place_write_scenes::resuming),
    ("flow-toggle-neither", place_write_scenes::neither),
    ("flow-toggle-narrow", place_write_scenes::narrow),
    (
        "pane-cache-estimated",
        panes::cache::scenes::alfonso_estimated,
    ),
    ("pane-cache-speed-hover", |s| {
        panes::cache::scenes::step_speed(s, true)
    }),
    (
        "pane-cache-speed-narrow",
        panes::cache::scenes::narrow_step_speed,
    ),
    (
        "pane-cache-history-reading",
        panes::cache::scenes::history_reading,
    ),
    (
        "pane-cache-history-first",
        panes::cache::scenes::history_first,
    ),
    (
        "pane-cache-history-failed",
        panes::cache::scenes::history_failed,
    ),
    (
        "pane-cache-history-runner",
        panes::cache::scenes::history_runner,
    ),
    (
        "pane-fleet-estimated",
        panes::cache::scenes::fleet_estimated,
    ),
    ("pane-room", |s| pane_alone(s, Component::Room)),
    ("shared-room-sending", shared_room_scenes::sending),
    ("shared-room-refused", shared_room_scenes::rejected),
    (
        "shared-room-removal-failed",
        shared_room_scenes::removal_failed,
    ),
    ("shared-room-creating", shared_room_scenes::creating),
    (
        "shared-room-create-refused",
        shared_room_scenes::creation_refused,
    ),
    (
        "shared-room-membership-refused",
        shared_room_scenes::membership_refused,
    ),
    ("shared-room-damaged", shared_room_scenes::damaged),
    ("shared-room-inviting", shared_room_scenes::inviting),
    ("shared-room-long", shared_room_scenes::long),
    (
        "shared-room-repair-question",
        shared_room_scenes::repair_question,
    ),
    ("shared-room-repaired", shared_room_scenes::repaired),
    ("shared-room-rebuilding", shared_room_scenes::rebuilding),
    ("shared-room-healthy", shared_room_scenes::healthy),
    ("shared-room-hub-list", shared_room_scenes::hub_list),
    ("shared-room-hub-room", shared_room_scenes::hub_room),
    ("shared-room-hub-moving", shared_room_scenes::hub_moving),
    ("shared-room-hub-unknown", shared_room_scenes::hub_unknown),
    ("shared-room-hub-dialog", shared_room_scenes::hub_dialog),
    (
        "shared-room-repair-in-progress",
        shared_room_scenes::in_progress,
    ),
    ("pane-room-live", |s| {
        live_room_posts_readings(s);
        pane_alone(s, Component::Room);
    }),
    // The room drawn from the pinned replies, with the person's own writing
    // in it. Nothing in these is sent: a scene only sets what the window
    // holds.
    ("pane-room-draft", |s| {
        live_room_posts_readings(s);
        pane_alone(s, Component::Room);
        panes::room_posts::write_draft(s, "Thanks, I'll read it this afternoon.");
    }),
    ("pane-room-urgent", |s| {
        live_room_posts_readings(s);
        pane_alone(s, Component::Room);
        panes::room_posts::write_draft(s, "@all Please read the notes before the review.");
    }),
    ("pane-room-sending", |s| {
        live_room_posts_readings(s);
        pane_alone(s, Component::Room);
        panes::room_posts::scene_post(s, "Looks right to me.", None);
    }),
    ("pane-room-unknown", |s| {
        live_room_posts_readings(s);
        pane_alone(s, Component::Room);
        let lost = alfonso_core::wire::rooms::EventFailure::Unknown(
            "Agent Coordination didn\u{2019}t answer in time.".into(),
        );
        panes::room_posts::scene_post(s, "Looks right to me.", Some(lost));
    }),
    ("pane-room-refused", |s| {
        live_room_posts_readings(s);
        pane_alone(s, Component::Room);
        let refused =
            alfonso_core::wire::rooms::EventFailure::Refused("The room has already ended.".into());
        panes::room_posts::scene_post(s, "Looks right to me.", Some(refused));
    }),
    ("pane-room-waiting", |s| {
        live_room_posts_readings(s);
        pane_alone(s, Component::Room);
        let waiting =
            alfonso_core::wire::rooms::EventFailure::TryLater(alfonso_core::wire::rooms::Wait {
                reason: "Agent Coordination can\u{2019}t be reached right now.".into(),
                unreachable: true,
                retry_after: None,
            });
        panes::room_posts::scene_post(s, "Looks right to me.", Some(waiting));
    }),
    ("pane-room-refused-unknown", |s| {
        use alfonso_core::wire::{Op, rooms};
        live_room_posts_readings(s);
        pane_alone(s, Component::Room);
        let refusal = serde_json::from_value(serde_json::json!({
            "code": "zz_unknown_code", "message": "A made-up refusal"
        }))
        .expect("a written refusal");
        let refused = rooms::post_outcome(
            Op::CoreRoomPost,
            Err(subc_client_rs::CallError::Module(refusal)),
        )
        .unwrap_err();
        panes::room_posts::scene_post(s, "Looks right to me.", Some(refused));
    }),
    ("pane-permissions", |s| {
        pane_outside(s, Component::Permissions)
    }),
    ("pane-permissions-live", |s| {
        live_permission_readings(s);
        pane_outside(s, Component::Permissions);
    }),
    ("pane-permissions-group", permission_group_scene),
    ("permission-revoking", |s| permission_scene(s, false)),
    ("permission-revoke-refused", |s| permission_scene(s, true)),
    ("permission-revoke-pending", |s| {
        permission_pending_scene(s, "Studio")
    }),
    ("permission-revoke-pending-long", |s| {
        permission_pending_scene(s, &"Northernfieldstationobservatory".repeat(3))
    }),
    ("pane-device_approvals", |s| {
        pane_alone(s, Component::DeviceApprovals)
    }),
    ("pane-device_approvals-live", |s| {
        live_device_approval_readings(s);
        pane_alone(s, Component::DeviceApprovals);
    }),
    ("pane-device_approvals-pair", |s| {
        device_approval_readings(s, "pair_read_marks_a_computer");
        pane_alone(s, Component::DeviceApprovals);
    }),
    // An answer that may have reached the account: its card says so and
    // offers only Check again.
    ("pane-device_approvals-unanswered", |s| {
        live_device_approval_readings(s);
        let card = s.data.device_approvals.pending().remove(0);
        let lost = alfonso_core::wire::device_approvals::lost_answer("no answer");
        s.data.device_approvals.answered(card, lost);
        pane_alone(s, Component::DeviceApprovals);
    }),
    ("device-approve-join", |s| {
        device_answer_scene(s, 0, false, false)
    }),
    ("device-cancel-join", |s| {
        device_answer_scene(s, 0, true, false)
    }),
    ("device-approve-removal", |s| {
        device_answer_scene(s, 1, false, false)
    }),
    ("device-answer-refused", |s| {
        device_answer_scene(s, 0, false, true)
    }),
    (
        "pane-analytics-runs-detail",
        panes::analytics::runs_scenes::detail,
    ),
    (
        "pane-analytics-runs-detail-calls",
        panes::analytics::runs_scenes::detail_calls,
    ),
    (
        "pane-analytics-runs-detail-continued",
        panes::analytics::runs_scenes::detail_continued,
    ),
    (
        "pane-analytics-runs-detail-long",
        panes::analytics::runs_scenes::detail_long,
    ),
    (
        "pane-analytics-runs-busy-detail",
        panes::analytics::runs_scenes::busy_detail,
    ),
    (
        "pane-analytics-runs-transcript-runs",
        panes::analytics::runs_scenes::transcript_runs,
    ),
    (
        "pane-analytics-runs-transcript",
        panes::analytics::runs_scenes::transcript,
    ),
    (
        "pane-analytics-runs-transcript-finding",
        panes::analytics::runs_scenes::transcript_finding,
    ),
    ("pane-analytics", |s| pane_alone(s, Component::Analytics)),
    ("pane-computers", |s| pane_alone(s, Component::Computers)),
    ("pane-computers-live", live_computers_scene),
    ("desktop-not-joined", |s| {
        desktop_scene(s, DesktopStep::NotJoined)
    }),
    ("desktop-row-not-joined", |s| {
        panes::computers::desktop::scenes::row_tells_why(s, false)
    }),
    ("desktop-row-not-paired", |s| {
        panes::computers::desktop::scenes::row_tells_why(s, true)
    }),
    ("desktop-may-be-listed", |s| {
        desktop_scene(s, DesktopStep::MayBeListed)
    }),
    ("desktop-sign-in", |s| desktop_scene(s, DesktopStep::Choose)),
    ("desktop-email", |s| desktop_scene(s, DesktopStep::Email)),
    ("desktop-asking", |s| desktop_scene(s, DesktopStep::Asking)),
    panes::computers::desktop::scenes::KEY_STORE_ASKING,
    panes::computers::desktop::scenes::KEY_STORE_LINUX_MISSING,
    panes::computers::desktop::scenes::KEY_STORE_LINUX_NO_DEFAULT,
    panes::computers::desktop::scenes::KEY_STORE_LINUX_LOCKED,
    panes::computers::desktop::scenes::KEY_STORE_MAC,
    panes::computers::desktop::scenes::KEY_STORE_WINDOWS,
    panes::computers::desktop::scenes::GITHUB_CODE,
    panes::computers::desktop::scenes::GITHUB_WAITING,
    panes::computers::desktop::scenes::GITHUB_COPIED,
    panes::computers::desktop::scenes::TYPE_CODE,
    panes::computers::desktop::scenes::HAS_ACCOUNT,
    panes::computers::desktop::scenes::KEY_UNPROVEN,
    panes::computers::desktop::scenes::APPROVED_KEY_UNPROVEN,
    ("desktop-sending", |s| {
        desktop_scene(s, DesktopStep::Sending)
    }),
    ("desktop-sign-in-failed", |s| {
        desktop_scene(s, DesktopStep::Failed)
    }),
    ("desktop-approval", |s| {
        desktop_scene(s, DesktopStep::Approving)
    }),
    ("desktop-approval-here", |s| {
        desktop_scene(s, DesktopStep::ApprovingHere)
    }),
    ("desktop-installing", |s| {
        desktop_scene(s, DesktopStep::Installing)
    }),
    ("desktop-joined", |s| desktop_scene(s, DesktopStep::Joined)),
    ("desktop-leaving", |s| {
        desktop_scene(s, DesktopStep::Leaving)
    }),
    ("desktop-leave-incomplete", |s| {
        desktop_scene(s, DesktopStep::Cleanup)
    }),
    panes::computers::desktop::scenes::NOT_OPENED,
    panes::computers::desktop::scenes::NEWER_ACCOUNT,
    ("desktop-unavailable", |s| {
        desktop_scene(s, DesktopStep::Unavailable)
    }),
    ("desktop-pairing", |s| {
        desktop_scene(s, DesktopStep::Pairing)
    }),
    ("desktop-pair-codes", |s| {
        desktop_scene(s, DesktopStep::Compare)
    }),
    ("desktop-codes-differ", |s| {
        desktop_scene(s, DesktopStep::Mismatch)
    }),
    ("desktop-paired", |s| desktop_scene(s, DesktopStep::Paired)),
    ("desktop-pair-waiting", |s| {
        desktop_scene(s, DesktopStep::PairWaiting)
    }),
    ("desktop-pair-unknown", |s| {
        desktop_scene(s, DesktopStep::PairUnknown)
    }),
    ("desktop-pair-checking", |s| {
        desktop_scene(s, DesktopStep::PairChecking)
    }),
    ("desktop-pair-refused", |s| {
        desktop_scene(s, DesktopStep::PairRefused)
    }),
    ("desktop-pair-expired", |s| {
        desktop_scene(s, DesktopStep::PairExpired)
    }),
    ("desktop-pair-cant-ask", |s| {
        desktop_scene(s, DesktopStep::PairCantAsk)
    }),
    ("desktop-long", |s| desktop_scene(s, DesktopStep::Long)),
    ("computers-unpair-armed", |s| {
        panes::computers::preview(s, panes::computers::Preview::Armed)
    }),
    ("computers-device-chooser", |s| {
        panes::computers::preview(s, panes::computers::Preview::Chooser)
    }),
    ("computers-code-armed", |s| {
        panes::computers::preview(s, panes::computers::Preview::Code)
    }),
    ("computers-permission-hold", |s| {
        panes::computers::preview(s, panes::computers::Preview::Holding)
    }),
    ("computers-attempt-refused", |s| {
        panes::computers::preview(s, panes::computers::Preview::Refused)
    }),
    ("computers-long", |s| {
        panes::computers::preview(s, panes::computers::Preview::Long)
    }),
    ("pane-artifacts-live", live_artifacts_scene),
    // The same pane as a live window draws it before anything about its
    // Alfonso was read, which the sample never shows.
    ("unread-board", |s| unread(s, Component::Board)),
    ("unread-work", |s| unread(s, Component::Work)),
    ("unread-timeline", |s| unread(s, Component::Timeline)),
    ("pane-context-live", live_context_scene),
    ("pane-breakdown-live", live_breakdown_scene),
    ("pane-breakdown-cursor", |s| {
        breakdown_part_scene(
            s,
            alfonso_core::context_parts::Row::ToolDefinitions,
            false,
            false,
        );
    }),
    ("pane-breakdown-tools", |s| {
        breakdown_part_scene(
            s,
            alfonso_core::context_parts::Row::ToolDefinitions,
            true,
            false,
        );
    }),
    ("pane-breakdown-prompt", |s| {
        breakdown_part_scene(
            s,
            alfonso_core::context_parts::Row::SystemPrompt,
            true,
            false,
        );
    }),
    ("pane-breakdown-long", |s| {
        breakdown_part_scene(
            s,
            alfonso_core::context_parts::Row::ToolDefinitions,
            true,
            true,
        );
    }),
    ("pane-context_map-live", live_context_map_scene),
    ("pane-context_map-kind", |s| {
        context_map_scene(s, true, false, false)
    }),
    ("pane-context_map-conversation", |s| {
        context_map_scene(s, false, true, false)
    }),
    ("pane-context_map-picked", |s| {
        context_map_scene(s, false, false, true)
    }),
    ("pane-step_log-live", |s| live_step_log_scene(s, None)),
    ("pane-step_log-wide", |s| {
        live_step_log_scene(s, Some("entry-1"))
    }),
    ("pane-step_log-opened", |s| {
        live_step_log_scene(s, Some("a1"))
    }),
    ("pane-step_log-opened-long", |s| {
        live_step_log_scene(s, Some("entry-1"))
    }),
    ("pane-step_log-preview", panes::step_log::scene::preview),
    ("step-dialog", |s| {
        panes::step_log::scene::dialog(s, "entry-1", false)
    }),
    ("step-dialog-reasoning", |s| {
        panes::step_log::scene::dialog(s, "a1", false)
    }),
    ("step-dialog-long", |s| {
        panes::step_log::scene::dialog(s, "long-words", true)
    }),
    ("pane-step_log-estimated", |s| {
        panes::step_log::scene::estimated_step_log_scene(s, None)
    }),
    ("step-dialog-reported-counts", |s| {
        panes::step_log::scene::estimated_dialog(s, 0)
    }),
    ("step-dialog-estimated-output", |s| {
        panes::step_log::scene::estimated_dialog(s, 1)
    }),
    ("step-dialog-estimated-input", |s| {
        panes::step_log::scene::estimated_dialog(s, 2)
    }),
    ("pane-step_log-speed", |s| {
        panes::step_log::scene::step_speed(s, None)
    }),
    ("step-dialog-speed-fast", |s| {
        panes::step_log::scene::step_speed(s, Some(0))
    }),
    ("step-dialog-speed-standard", |s| {
        panes::step_log::scene::step_speed(s, Some(1))
    }),
    ("step-dialog-speed-unconfirmed", |s| {
        panes::step_log::scene::step_speed(s, Some(2))
    }),
];

/// Starts keyboard focus in the first matching pane when taking a screenshot.
fn status_focus(s: &mut App, matches: impl Fn(Component) -> bool) {
    *s.windows.scene_mut().status_scene_focus = s
        .windows
        .scene()
        .view
        .root
        .panes()
        .into_iter()
        .find_map(|(id, component)| matches(component).then_some(id));
}

/// Shows the `component` pane of the first Alfonso on the rail in a view of
/// its own.
fn pane_alone(s: &mut App, component: Component) {
    if let Some(agent) = rail::order(&s.model, None).first() {
        s.show_pane_alone(agent.id.clone(), component);
    }
}

/// Shows a `component` pane alone on the page outside any Alfonso's group,
/// beside the collapsed rail, as the Computers place holds Permissions: a
/// pane there is about the whole computer, not one Alfonso.
fn pane_outside(s: &mut App, component: Component) {
    *s.windows.scene_mut().rail_open = false;
    s.set_shown_root(views::Node::pane(2, component));
}

fn app() -> rune::App<App> {
    app_with_size((1440., 900.), (720., 480.))
}

fn app_with_size(size: (f32, f32), min_size: (f32, f32)) -> rune::App<App> {
    app_with_state(size, min_size, App::new)
}

fn app_with_state(size: (f32, f32), min_size: (f32, f32), init: fn() -> App) -> rune::App<App> {
    fonts::register_question_serif();
    let spec = AppSpec {
        min_size: Some(min_size),
        scenes: scene_table::picture_scenes(),
        setup: Some(windows::setup),
        poll: Some(windows::poll),
        on_key: Some(windows::on_key),
        // The window draws its text in each system's own font. The list
        // names macOS's ("System Font" is Rune's name for it) and
        // Windows's; where neither exists, as on Linux, text is in Inter,
        // which Rune carries, so it does not depend on what is installed.
        families: ("System Font, Segoe UI, Inter", "ui-monospace"),
        ..AppSpec::new(instance::Run::current().window_title(), size, init, view)
    };
    rune::App::new(spec)
        .on_frame_stage(frame_log::stage)
        // When the event loop wakes, sleeps and handles each event, so the
        // log can say which event a stuck window thread is in, and never
        // takes a loop at rest for a stuck one (`hang_watch.rs`). Every
        // window opened beside this one registers it too (`windows::spec`).
        .on_event_loop(hang_watch::event_loop)
        // The app draws its own title bar, with the window's buttons over
        // it: macOS keeps its traffic lights, Windows gets caption buttons
        // Rune draws. On Linux the system's title bar stays above it.
        .titlebar(Titlebar::new(shell::TITLE_BAR))
        // Tab visits buttons and lists too. Without it Rune follows the
        // macOS setting, where by default Tab stops only at text fields.
        .tab_visits_controls(true)
        // The status page's see-through brain, drawn on the window's own
        // graphics device into the slot the page leaves for it. Every
        // window opened beside this one takes its own (`windows::spec`).
        .compositor(panes::status_page::compositor())
        // Finishes timing picture opens and reports a missing status-page compositor.
        .on_frame_drawn(windows::frame_drawn)
        // Keep native Linux trackpad scrolling clamped to the viewport,
        // without Rune adding coasting or a bounce after the gesture.
        .trackpad_momentum(false)
        // For the input gate (`gate.rs`): when the window becomes active or
        // stops being, and, on macOS, no click that only brings the window
        // forward reaches a control.
        .on_focus(windows::focus)
        .on_key_capture(windows::capture_key)
        .macos_window(MacWindowOptions::default().accepts_first_mouse(false))
        // Turn off font smoothing on macOS to avoid thickening the text.
        // Elsewhere keep the framework's default.
        .font_smoothing(if cfg!(target_os = "macos") {
            rune::FontSmoothing::Off
        } else {
            rune::FontSmoothing::default()
        })
}

fn main() {
    #[cfg(target_os = "linux")]
    linux_startup::disable_dumps();
    #[cfg(target_os = "linux")]
    linux_startup::name_process();
    #[cfg(target_os = "linux")]
    linux_startup::pass_no_open_files_on();
    // Before anything slow, so no other build can have taken this one's place
    // on the disk.
    module_health::recovery::remember_program();
    #[cfg(target_os = "linux")]
    if instance::only_checks_start() {
        linux_startup::check_only();
    }
    #[cfg(feature = "chat-probe")]
    if std::env::args().nth(1).as_deref() == Some("--chat-probe") {
        // Its exit code says what it found, and `main` returns none.
        let found = chat_list_probe::run(std::env::args().skip(2));
        std::process::exit(i32::from(found));
    }
    // Register the question's face before any window or picture is built, so
    // no text is first measured in a fallback face and moves on a later frame.
    fonts::register_question_serif();
    #[cfg(target_os = "windows")]
    // The build script writes Alfonso.ico as icon resource 1. Rune loads that
    // resource for every window, including windows opened after startup.
    rune::set_app_icon_resource(1);
    #[cfg(target_os = "linux")]
    // Desktops without the window icon protocol use this id to find the icon
    // through the entry that CortexKit's setup writes.
    rune::set_app_id("io.cortexkit.alfonso-desktop");
    // Rune's argument parser can exit on --help, so print Alfonso's options first.
    #[cfg(feature = "tooling")]
    scene_appearance::print_usage_with_runes_help();
    #[cfg(target_os = "linux")]
    if std::env::var_os("RUNE_LINUX_FRAME").is_none() {
        // On a Wayland desktop that gives windows no frame of its own
        // (GNOME's, for one), Rune by default drops the toolkit's frame and
        // puts the caption buttons and the resize edges into the app's own
        // top band. This app draws its own title bar there, and was laid
        // out under the toolkit's frame, so it keeps that frame. The
        // variable is the only switch Rune offers for this, and a value the
        // person set is left alone.
        // SAFETY: startup is still single-threaded. Keep this before the
        // Vulkan probe, since opening a graphics driver can start threads.
        unsafe { std::env::set_var("RUNE_LINUX_FRAME", "0") };
    }
    // A live Linux window must not let the Vulkan loader read code from the
    // user's home. Runs for pictures or scripts cannot send actions or save
    // changes and keep Rune's usual renderer.
    #[cfg(target_os = "linux")]
    if !rune::tooling::is_headless() && !instance::has_script_args() {
        if let Err(error) = rune::use_linux_vulkan_without_loader() {
            linux_startup::exit_for_vulkan_error(error);
        }
        linux_startup::check();
        linux_startup::reach_the_portal();
    }
    // Rune takes its own flags (`--snap`, `--scene`, …) from the command
    // line and hands back the rest. The setup program has none of them: no
    // argument changes what it opens on.
    let args: &[String] = if alfonso_core::instance::is_setup_program() {
        &[]
    } else {
        rune::tooling::extra_args()
    };
    #[cfg(feature = "tooling")]
    let poll_log = args.iter().any(|arg| arg == "--poll-log");
    #[cfg(feature = "tooling")]
    let probe = args.iter().any(|arg| arg == "--page-view-probe");
    #[cfg(not(feature = "tooling"))]
    let probe = false;
    // The word after `flag`, if the flag was given.
    let after = |flag: &str| {
        let at = args.iter().position(|arg| arg == flag)?;
        args.get(at + 1).cloned()
    };
    let approvals = if args.iter().any(|arg| arg == "--approvals") {
        let Some(path) = after("--approvals").filter(|path| !path.starts_with("--")) else {
            eprintln!("--approvals needs the path to a recorded approvals page.");
            std::process::exit(2);
        };
        Some(path.into())
    } else {
        None
    };
    // Recorded cards belong in an offline window, never alongside live cards.
    let sample = approvals.is_some() || probe || args.iter().any(|arg| arg == "--sample");
    #[cfg(feature = "tooling")]
    let sample_appearance = scene_appearance::from_args(args).unwrap_or_else(|error| {
        eprintln!("{error}");
        std::process::exit(2);
    });
    let run = instance::Run::start(sample);
    #[cfg(target_os = "linux")]
    desktop_icon::start_default(run);
    if approvals.is_some() && run.has_real_window() {
        eprintln!(
            "--approvals requires a headless or scripted run, such as --snap or --window-script."
        );
        std::process::exit(2);
    }
    // `--pages` shows an agent's page and a video on a system where the page
    // view's measurement hasn't run yet; see `native_page::shows_pages`.
    if args.iter().any(|arg| arg == "--pages") {
        panes::document::native_page::ask_for_pages();
    }
    // One copy runs at a time; a second one leaves before it opens anything,
    // once the person has seen the window that is open or was told of it. The
    // setup program has a lock of its own, so it runs beside the app. The
    // app's last step gives the lock up again, once the app has quit.
    let Ok(running) = instance::only_copy(run) else {
        return;
    };
    // Opened from the Dock or the Start menu, nothing keeps standard error,
    // so the log also goes to a file. Only the copy that holds the lock
    // writes it: a second copy that leaves again must not set aside the
    // running copy's log, and a headless or scripted run has no lock.
    let log = running
        .as_ref()
        .and_then(|_| alfonso_core::instance::log_file())
        .and_then(|path| {
            fed_log::install(&path);
            alfonso_core::log::background()
                .map_err(|error| alfonso_core::log_line!("log: couldn't start the writer: {error}"))
                .ok()
        });
    run.desktop(notifications::identify);
    #[cfg(target_os = "macos")]
    run.desktop(presence::stay_awake);
    // Writes to the log where the window thread is stuck when a frame or an
    // event takes seconds (`hang_watch.rs`). Only for a window a person
    // uses: a run a script drives, or one that draws pictures with no
    // window (`--snap`), has its own time limit.
    if run.has_real_window() {
        hang_watch::start();
    }
    state::OPTIONS
        .set(Options {
            sample,
            #[cfg(feature = "tooling")]
            sample_appearance,
            // `--frame-kit` draws the title bar and the rail with Rune
            // kit's own parts, to compare them with this app's.
            frame: if args.iter().any(|arg| arg == "--frame-kit") {
                Frame::Kit
            } else {
                Frame::Own
            },
            // `--alone NAME` shows that Alfonso's chat and nothing else,
            // or with `--pane step_log` that pane of it, named as a saved
            // view names it; `--level work` opens chats at that level;
            // `--recorded DIR` gives the sample's first Alfonso the chat
            // saved in DIR.
            alone: after("--alone"),
            pane: after("--pane")
                .and_then(|name| serde_json::from_value(serde_json::Value::String(name)).ok()),
            recorded: after("--recorded"),
            approvals,
            notification_cache: notifications::creature::Cache::for_run(
                run,
                running.as_ref(),
                dirs::cache_dir,
            ),
            level: after("--level").and_then(|name| {
                Level::ALL
                    .into_iter()
                    .find(|level| level.name().eq_ignore_ascii_case(&name))
            }),
        })
        .ok();
    let config = run.saved_files(
        (!sample)
            .then(alfonso_core::instance::desktop_config_dir)
            .flatten(),
    );
    // Before anything reads the saved files, the window file included.
    state::saved_files::start(run, config.as_deref());
    let window = if !run.has_real_window() {
        app()
    } else {
        use alfonso_core::placement::{DEFAULT_SIZE, MIN_SIZE};
        app_with_size(DEFAULT_SIZE, MIN_SIZE)
    };
    #[cfg(feature = "tooling")]
    if poll_log {
        poll_log::start();
    }
    // Rune ends the process from inside its event loop, so what a run with
    // windows still does after its quit can't stand below.
    placement::last_step::LastStep::of_process().keep(running, log);
    rune::fast_exit(placement::last_step::run);
    placement::run(
        window,
        config.as_deref(),
        run.has_real_window(),
        run.looks_only(),
        probe,
    );
    placement::last_step::run();
    if probe {
        println!("probe: the reader closed without a verdict");
        std::process::exit(2);
    }
}
