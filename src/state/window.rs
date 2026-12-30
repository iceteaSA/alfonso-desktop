//! What each window shows on its own: its page and history, the Alfonso it
//! follows, its rail and the rail's line, its dialog and menus, its panes'
//! keyboard focus and rings and layout mode, its input gate and holds, and
//! its chat readers. Everything else in [`App`](super::App) is shared by
//! every window: the daemon's data, the pages and their layouts, unsent
//! drafts and the person's settings.

use std::cell::Cell;
use std::collections::HashMap;
use std::time::Instant;

use alfonso_core::gate::Gate;
use alfonso_core::history::Place;
use alfonso_core::hold::Holds;
use alfonso_core::panes::rail::RailList;
use alfonso_core::views::WindowPages;
use alfonso_core::wire::transcript::Key;
use rune::TextEdit;
use rune_kit::shell::TabDragState;

use super::{GapDrag, Holding, reset_hold};
use crate::chat::pane::PaneChat;
use crate::gate::Presses;
use crate::layout_mode::PaneDrag;
use crate::shown::{Shown, ShownBy};

mod magic_view;
mod pane_views;
pub(crate) use magic_view::MagicView;
pub(crate) use pane_views::PaneViews;
pub(crate) mod boxes;

/// A window's own part of the shared pages, as core keeps it for every
/// window alike: the page it shows, its Back and Forward, the Alfonso it
/// picked for each group and the tab it picked for each pane, its layout
/// undo, zooms and group cursors, and the pane, gap or title-tab drag under
/// way. A title-tab drag needs no payload here: the tab's own press and the
/// kit's strip keep where it is, and this only says one is live.
pub(crate) type ShownPages = WindowPages<PaneDrag, GapDrag, ()>;

/// The key Rune gives the window that `rune::App::run` opens. A headless
/// runtime has no key; it stands in for that window.
pub(crate) const MAIN: &str = "main";

/// The window a named scene sets up and draws: a scene opens the main
/// window alone.
pub(crate) const SCENE: Option<&str> = Some(MAIN);

/// The first window, for a test that opens one window and acts in it.
#[cfg(test)]
pub(crate) const FIRST: Option<&str> = Some(MAIN);

/// The key of the window numbered `number` that Rune opens beside the main
/// window, sharing the app's state. The main window is number 1, so a start
/// that opens saved windows 2, 3 and on knows their keys before any of them
/// is registered.
pub(crate) fn shared_key(number: u64) -> String {
    format!("window-{number}")
}

/// One registered window, by the number it was registered under. Numbers
/// only grow, so an id kept by a closure or a reply that arrives later
/// never names a window that opened after the one it was made in: once
/// that window has closed, the id names none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WindowId(u64);

/// A split drawn in a window: whose panes it lays out, none for the page's
/// and otherwise a quick session's in one visit, and its path among them. A
/// session's splits have the paths the page under it has too.
pub(crate) type SplitAt = (
    Option<crate::source::quick_sessions::area::visit::Space>,
    String,
);

/// What names a window: the key Rune runs a hook or a draw with, or a
/// [`WindowId`] kept from one.
pub trait Which: Copy {
    #[doc(hidden)]
    fn find(self, windows: &Windows) -> Option<usize>;

    /// Its place among the windows that are just closing.
    #[doc(hidden)]
    fn find_leaving(self, windows: &Windows) -> Option<usize>;
}

/// The key `Tx::window_key` or `Cx::window_key` gives. No key names the
/// main window, as a headless runtime's hooks and draws have none.
impl Which for Option<&str> {
    fn find(self, windows: &Windows) -> Option<usize> {
        let key = self.unwrap_or(MAIN);
        windows.list.iter().position(|entry| entry.key == key)
    }

    fn find_leaving(self, windows: &Windows) -> Option<usize> {
        let key = self.unwrap_or(MAIN);
        windows.leaving.iter().position(|entry| entry.key == key)
    }
}

impl Which for WindowId {
    fn find(self, windows: &Windows) -> Option<usize> {
        windows.list.iter().position(|entry| entry.number == self.0)
    }

    fn find_leaving(self, windows: &Windows) -> Option<usize> {
        windows
            .leaving
            .iter()
            .position(|entry| entry.number == self.0)
    }
}

/// Every open window's own state, in the order the windows were registered.
///
/// It is a field of `App` rather than a method on it so that a handler can
/// hold a window's dialog or holds while it reads the shared model and data
/// beside them: the borrow is on this field alone, not on all of `App`.
pub struct Windows {
    list: Vec<Entry>,
    /// The windows that closed since the last poll. Rune winds a window
    /// down after its close hook has run and may still ask for the text of
    /// the field that had the keyboard then, by the id its draw kept. That
    /// question is answered from here; nothing else counts these as windows.
    leaving: Vec<Entry>,
    /// The number the next window registered takes. Numbers only grow, so
    /// a window that closed never lends its number, or the choices and
    /// saved record kept under it, to a later one.
    next: u64,
}

struct Entry {
    key: String,
    number: u64,
    state: WindowState,
}

impl Windows {
    /// The windows of a run that opens one: the main window, number 1.
    pub(crate) fn one(state: WindowState) -> Self {
        Self {
            list: vec![Entry {
                key: MAIN.to_owned(),
                number: 1,
                state,
            }],
            leaving: Vec::new(),
            next: 2,
        }
    }

    /// Adds a window under the key Rune gives it, after every window
    /// already open, and returns its number. Core's rules for the shared
    /// pages and the window file name each window by that number; the new
    /// one takes a number no window has had, so choices kept for one window
    /// never reach another.
    pub(crate) fn register(&mut self, key: &str, state: WindowState) -> u64 {
        assert!(
            self.list.iter().all(|entry| entry.key != key),
            "a window is registered as {key:?} already"
        );
        let number = self.next;
        self.next += 1;
        self.list.push(Entry {
            key: key.to_owned(),
            number,
            state,
        });
        number
    }

    /// Adds a window that Rune opens as a window sharing the app's state,
    /// under a key of its own made from its number, and returns both.
    pub(crate) fn add(&mut self, state: WindowState) -> (u64, String) {
        let key = shared_key(self.next);
        let number = self.register(&key, state);
        (number, key)
    }

    /// Forgets a window that closed while another stays open. The first
    /// window is then the one registered after it. The last window is never
    /// forgotten: the app ends with it.
    pub(crate) fn remove(&mut self, which: impl Which) {
        assert!(self.list.len() > 1, "the last window is never forgotten");
        let at = self.at(which);
        let entry = self.list.remove(at);
        self.leaving.push(entry);
    }

    /// Lets go of the windows that closed before this poll: Rune winds a
    /// window down in the same event that closed it, so none is asked for
    /// any more.
    pub(crate) fn drop_leaving(&mut self) {
        self.leaving.clear();
    }

    /// Whether a window is registered under the key a hook runs with, or
    /// under an id kept from one. A window that closed alone is not, though
    /// Rune may still run a hook in it while the app quits.
    pub(crate) fn has(&self, which: impl Which) -> bool {
        which.find(self).is_some()
    }

    /// The window `which` names while it is registered. Rune can still lay
    /// out the last frame of a window that has just closed, and the
    /// callbacks of that layout then find no window to note it in.
    pub(crate) fn live_mut(&mut self, which: impl Which) -> Option<&mut WindowState> {
        let at = which.find(self)?;
        Some(&mut self.list[at].state)
    }

    /// Where the window `which` names stands in the list. A hook or a draw
    /// runs only in a registered window, so a key that names none is a
    /// mistake.
    fn at(&self, which: impl Which) -> usize {
        which
            .find(self)
            .unwrap_or_else(|| panic!("no window is registered as that"))
    }

    /// The id of the window registered under `key`, the key Rune runs a
    /// hook or a draw with; none once that window has closed.
    pub(crate) fn id(&self, key: Option<&str>) -> Option<WindowId> {
        key.find(self).map(|at| WindowId(self.list[at].number))
    }

    /// The id of the window a hook runs in, which is registered.
    pub(crate) fn id_of(&self, which: impl Which) -> WindowId {
        WindowId(self.list[self.at(which)].number)
    }

    /// The key Rune knows the window by, which asking Rune to bring it
    /// forward names.
    pub(crate) fn key(&self, which: impl Which) -> &str {
        &self.list[self.at(which)].key
    }

    /// The id of the window registered under `number`, while it is open.
    pub(crate) fn numbered_id(&self, number: u64) -> Option<WindowId> {
        let id = WindowId(number);
        self.has(id).then_some(id)
    }

    /// The state of the window a handler runs in, by the key
    /// `Tx::window_key` gives it, or of the window an id names.
    pub fn get(&self, which: impl Which) -> &WindowState {
        if let Some(at) = which.find(self) {
            return &self.list[at].state;
        }
        match which.find_leaving(self) {
            Some(at) => &self.leaving[at].state,
            None => panic!("no window is registered as that"),
        }
    }

    pub fn get_mut(&mut self, which: impl Which) -> &mut WindowState {
        if let Some(at) = which.find(self) {
            return &mut self.list[at].state;
        }
        match which.find_leaving(self) {
            Some(at) => &mut self.leaving[at].state,
            None => panic!("no window is registered as that"),
        }
    }

    /// The window `which` names, if it is still open: a reply or a timer
    /// that a window started finds its window gone once it has closed.
    pub fn find(&self, which: impl Which) -> Option<&WindowState> {
        which.find(self).map(|at| &self.list[at].state)
    }

    pub fn find_mut(&mut self, which: impl Which) -> Option<&mut WindowState> {
        which.find(self).map(|at| &mut self.list[at].state)
    }

    /// The number core's page rules know the window by.
    pub(crate) fn number(&self, which: impl Which) -> u64 {
        self.list[self.at(which)].number
    }

    /// Every window by the number core's page rules and the window file
    /// know it by, in the order they were registered.
    pub(crate) fn numbered(&self) -> impl Iterator<Item = (u64, &WindowState)> {
        self.list.iter().map(|entry| (entry.number, &entry.state))
    }

    /// Every window by the number core's page rules know it by.
    pub(crate) fn numbered_mut(&mut self) -> impl Iterator<Item = (u64, &mut WindowState)> {
        self.list
            .iter_mut()
            .map(|entry| (entry.number, &mut entry.state))
    }

    /// Every window's id, in the order they were registered.
    pub(crate) fn ids(&self) -> Vec<WindowId> {
        self.list
            .iter()
            .map(|entry| WindowId(entry.number))
            .collect()
    }

    /// Every window's own part of the pages, by number, for a page edit
    /// that must leave each of them right before any of them draws again.
    pub(crate) fn pages_mut(&mut self) -> impl Iterator<Item = (u64, &mut ShownPages)> {
        self.list
            .iter_mut()
            .map(|entry| (entry.number, &mut *entry.state.pages))
    }

    /// The first window registered: the one whose `focus` and `rail_list`
    /// fill the pages' empty groups and are saved with the pages. Only those
    /// rules read it; a draw reads the window it draws, and a handler the
    /// window it runs in.
    pub(crate) fn first_window(&self) -> &WindowState {
        &self.list[0].state
    }

    /// The first window's id ([`Self::first_window`]).
    pub(crate) fn first_id(&self) -> WindowId {
        WindowId(self.list[0].number)
    }

    /// The window a named scene sets up before it is drawn. A scene opens
    /// one window, so this is the first; nothing but a scene's setup reads
    /// it.
    pub(crate) fn scene(&self) -> &WindowState {
        &self.list[0].state
    }

    pub(crate) fn scene_mut(&mut self) -> &mut WindowState {
        &mut self.list[0].state
    }

    /// The first window, for a test that opens one window and checks it.
    #[cfg(test)]
    pub fn first(&self) -> &WindowState {
        &self.list[0].state
    }

    #[cfg(test)]
    pub fn first_mut(&mut self) -> &mut WindowState {
        &mut self.list[0].state
    }

    /// Every window, in the order they were registered.
    pub fn iter(&self) -> impl Iterator<Item = &WindowState> {
        self.list.iter().map(|entry| &entry.state)
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut WindowState> {
        self.list.iter_mut().map(|entry| &mut entry.state)
    }
}

// Fields kept plain so panes depend on each member, not the entire aggregate:
// | Field | Reason |
// | --- | --- |
// | WindowState::chat_arrivals | Only the poll reads it, to tell Rune which lists had something arrive. |
// | WindowState::chat_gliding | A poll writes it with what arrived, which draws the chat by itself, and lets it go once the rows rest, which changes nothing. |
// | WindowState::chat_ring_positions | Layout records stop bounds for key events; no view draws from the bounds. |
// | WindowState::work_search | Only the status line is drawn; it has its own cell. Handlers own the reads and cached rows. |
// | WindowState::arrival_read_failure | Only the handlers that open and close this window's dialogs, and its poll, hold or use the fallback. |
// | WindowState::title_layout | The last tab hit boxes are read only when a tab drag ends. |
// | WindowState::blur_due | Read only by the window's next poll, which then takes the keyboard back; no view draws it. |
// | WindowState::left_pane | Read only by the press that opens a quick session over the page, for Back; no view draws it. |
// | WindowState::pressed_at | Read only by a press of a dialog's ×, to tell one meant for it; no view draws it. |
// | WindowState::kept | Written and read only by the presses that open and leave a quick session; no view draws it. |
// | WindowState::scrolls_kept | Written and read only by the window's own poll, which tells Rune; no view draws it. |
// | WindowState::scale | The window's own draw notes it, to work out what the shared avatars are drawn for; no view reads it. |
// | WindowState::on_screen | Read only by the poll's demand, which every window's poll works out alike; no view draws it. |
// | WindowState::panes | Each pane's own view state has its own cell inside PaneViews. |
// | WindowState::boxes | A group of cells, one for each kind of message box or dialog width; `Boxes` lists them. |
// | WindowState::notice_clicks | Read only by the window's own poll, which opens what each names; no view draws it. |
// | WindowState::sign_ins_due | Read only by the window's own poll, which then moves its keyboard; no view draws it. |
// | WindowState::status_page_sight | Read only by the status page's poll, which works out the daemon reads the window needs; no view draws it. |
// | WindowState::recovery_words | A new recovery key's words, kept out of every cell so no change tracking holds them; they come and go only with a step of the dialog's own cell, which redraws them. |
// | WindowState::least_size | Read and written only by the window's own poll, which tells the system the least size it keeps the window at; no view draws it. |
// | WindowState::native_dark | Tracks only which appearance the window has requested for its native controls. Views read the shared palette. |
// | WindowState::analytics_switches | Read only when the window's place is worked out for its history; no view draws it, and every switch also changes the shared tab, which redraws. |
// | WindowState::departures | Read only by the computer check's poll and press, which compare it with the count at the press; no view draws it. |
// | WindowState::hovered_link | Read only by the press that opens a menu, which offers the commands of the link under it; no view draws it. |
pub struct WindowState {
    /// The view tabs' drag, which the kit's tab strip keeps here between
    /// frames.
    pub tab_drag: Shown<TabDragState>,
    /// A brief notice about closing a page.
    pub(crate) page_toast: Shown<Option<crate::pages::Notice>>,
    /// The page or place showing and what this window chose on the shared
    /// pages ([`ShownPages`]).
    pub(crate) pages: Shown<ShownPages>,
    /// The page or place showing as this window shows it: the shared tree
    /// with this window's picks and tabs applied. `App::refresh_views` keeps
    /// it, and everything that reads which Alfonso a group follows or which
    /// tab a pane shows reads it.
    pub(crate) view: Shown<crate::views::View>,
    /// Whether the rail shows names beside the creatures.
    pub rail_open: Shown<bool>,
    /// What the rail lists and in what order, as last applied in this
    /// window: the order, and the workspaces and projects chosen, none for
    /// every workspace. Fleet and the Artifacts place follow it too. Saved
    /// with the window's record.
    pub rail_list: Shown<RailList>,
    /// The Alfonso last picked on the rail or reached by focusing a group.
    /// A group made without an Alfonso takes this one first.
    pub focus: Shown<String>,
    /// The pane holding the keyboard, itself or through a control inside it.
    pub focused_pane: Shown<Option<u64>>,
    /// The pane of the page showing that last gave the keyboard up. Pressing
    /// a session in the rail takes the keyboard from the pane before the
    /// session opens over it.
    pub(super) left_pane: Option<u64>,
    /// When Return, Space or a typed key last went to anything but a dialog's
    /// ×, with the window's `departures` then, for
    /// [`crate::ui::means_to_close`]. Never drawn.
    pub(crate) pressed_at: Option<(Instant, u64)>,
    /// What Back shows again of the page a quick session covers.
    pub(super) kept: Option<super::covered::Kept>,
    /// A screenshot scene's initial focus, applied once the panes exist.
    pub status_scene_focus: Shown<Option<u64>>,
    /// Whether Fleet stands in this window though no Fonso is active, for its
    /// archive cards: the start page's link opened it, until the window shows
    /// another page.
    pub(crate) archive_opened: Shown<bool>,
    /// Why the system's folder window didn't open for the start page's
    /// Project partner, until that is pressed again or the window shows
    /// another page.
    pub(crate) start_picker_problem: Shown<Option<&'static str>>,
    /// Whether the panes are showing letters for the next key to pick one.
    pub pane_letters: Shown<bool>,
    /// Whether the pointer, not the keyboard, moved focus last in this
    /// window, as Rune keeps it for its own focus rings (`:focus-visible`),
    /// which it doesn't tell the draw. A pane draws the ring on its picked
    /// row only while this is false (`panes::shows_ring`). False until a
    /// press: a picture, which no pointer drives, shows its panes as the
    /// keyboard leaves them.
    pub pointer_led: Shown<bool>,
    /// Whether the person clicked in this window after the last Escape and
    /// the last key that navigates. Focus that the program moves changes
    /// `pointer_led`, but not this, so typing goes to a message box only
    /// after a real click (`chat::pointer_typing`).
    pub(crate) clicked: Shown<bool>,
    pub(crate) layout: Shown<crate::layout_mode::LayoutMode>,
    /// Where each split of the view showing was last drawn: x, y, width and
    /// height in window points.
    pub(crate) split_rects: Shown<HashMap<SplitAt, [f32; 4]>>,
    /// The gap the pointer is over, as its split and its place there.
    pub(crate) gap_hover: Shown<Option<(SplitAt, usize)>>,
    /// The line between the rail's Alfonsos and places, and More's panel.
    /// Windows of different heights want the line in different places, so
    /// each keeps its own, saved in its record.
    pub(crate) rail_split: Shown<crate::rail::split::RailSplit>,
    /// The reader of each Chat pane, and of the transcript a dialog shows, by
    /// page and pane number.
    pub(super) pane_chats:
        ShownBy<super::chat_readers::ReaderKey, HashMap<super::chat_readers::ReaderKey, PaneChat>>,
    /// How far each Chat pane had followed its chat when this window last
    /// drew it, by the pane's number.
    pub(super) chat_arrivals: HashMap<u64, (u64, u64)>,
    /// The Chat panes whose rows may still move for something that arrived.
    /// Their lists may glide in every draw until then, though the window's root
    /// lands every other change at once.
    pub(crate) chat_gliding: HashMap<u64, super::chat_readers::Glide>,
    pub(crate) chat_ring_positions: crate::chat::ring::Positions,
    pub(crate) chat_detail_open: Shown<Option<crate::chat::detail::Opened>>,
    /// The Chat or Room pane whose message box holds the keyboard, so the
    /// status bar names the keys that work while the person types there.
    pub(crate) chat_typing: Shown<Option<u64>>,
    /// The Chat pane with words selected in it, so the status bar can tell
    /// whether Quote has words to take.
    pub(crate) chat_selected: Shown<Option<u64>>,
    /// Only while the keyboard is showing a chat card's time. Moving the
    /// pointer restores normal hover help without moving the keyboard ring.
    pub(crate) chat_time_by_key: Shown<Option<u64>>,
    /// The Chat panes on their way to a message, and those that say why they
    /// didn't get to one.
    pub(crate) going: Shown<crate::chat::going::Goings>,
    /// Takes what is typed for a chat the window no longer holds, so a key
    /// that arrives after its chat went has somewhere to land.
    pub(super) stray_draft: Shown<TextEdit>,
    /// The Alfonso to show alone as soon as the fleet has it, by name
    /// ([`Options::alone`](super::Options::alone)).
    pub(super) alone: Shown<Option<String>>,
    /// When the window next draws by itself, for the next words of a reply
    /// being written.
    pub(super) wake_at: Shown<Option<Instant>>,
    /// The shared live model's next minute redraw, on Rune's clock.
    pub(super) model_clock_at: Shown<Option<f64>>,
    /// The gate every write passes before it is sent (`crate::gate` says
    /// what this app reports to it).
    pub gate: Shown<Gate>,
    /// The run of clicks under way, which tells the gate a second click
    /// from a first.
    pub presses: Shown<Presses>,
    /// Where the window's root was last on the screen; none before Rune
    /// has said.
    pub placed: Shown<Option<[f32; 4]>>,
    /// Whether the window is the active one, as Rune last said. The room's
    /// read position moves only while it is.
    pub window_active: Shown<bool>,
    /// The hold on a control that acts only once it has been held for a
    /// while. One for the whole window.
    pub holds: Shown<Holds>,
    /// The hold that is on, as this window times it.
    pub(super) holding: Shown<Option<Holding>>,
    pub(super) reset_focus_return: Shown<Option<reset_hold::FocusReturn>>,
    /// The hints that follow an early release of Stop, each with when it is
    /// due to go on the window's clock in seconds, the chat it shows in, and
    /// the instant its stop record keeps it until.
    pub(super) hint_due: Shown<Vec<(f64, Key, Instant)>>,
    /// The dialog open over the window, if any.
    pub dialog: Shown<Option<crate::dialog::Dialog>>,
    /// The import sheet while it is closed: its picks and choices, which
    /// opening it again in this window finds.
    pub(crate) import049: Shown<Option<Box<crate::dialog::import049::Opened>>>,
    /// The hire form that opened Sign-ins & keys or AI Model Routing.
    pub(crate) hire_away: Shown<Option<Box<crate::dialog::hire::Opened>>>,
    pub(crate) work_search: crate::dialog::work::lookup::Search,
    /// The words of the chat card this window's work or chart was opened
    /// from, shown in its place if its first read fails.
    pub(crate) arrival_read_failure: Option<crate::chat::arrival::ReadFailure>,
    pub(crate) covered_dialogs: Shown<Vec<(crate::dialog::Dialog, Option<String>)>>,
    pub(crate) native_pages: Shown<crate::panes::document::native_page::Host>,
    /// The short menu open above the window's body, if any.
    pub menu: Shown<Option<crate::menu::Opened>>,
    /// The panel the rail's header opened, if any: Filter and sort with its
    /// unapplied changes, the New menu, or the collapsed rail's list menu.
    pub(crate) rail_panel: Shown<crate::rail::panel::Window>,
    /// The searchable list of choices open under a button, if any.
    pub(crate) picker: Shown<crate::ui::picker::Window>,
    /// The Runs tab's filter picker open in this window, with its draft.
    pub(crate) runs_filter: Shown<crate::panes::analytics::runs_filters::Picker>,
    /// A command picked in the list, to run once its modal has returned focus.
    pub(crate) pending_command: Shown<Option<(crate::panes::commands::Pending, f64)>>,
    /// The open Notices panel and the focus it will return to.
    pub notices_panel: Shown<crate::notices_panel::Window>,
    pub approvals_panel: Shown<Option<crate::approvals_panel::Opened>>,
    pub(crate) title_layout: crate::shell::TitleLayout,
    /// The names list opened by the room or chat that holds the keyboard.
    pub(crate) composer_mentions: Shown<crate::composer_mentions::Window>,
    pub(crate) composer_commands: Shown<crate::chat::slash::Window>,
    pub(crate) palette_previews:
        Shown<std::cell::RefCell<Vec<alfonso_core::wire::commands::AppPreviewRequest>>>,
    /// Set when another window's edit took away the page or pane holding
    /// this window's keyboard: its next poll, which has this window's own
    /// `Tx`, gives the keyboard back to the window.
    pub(crate) blur_due: bool,
    /// Whether the window was on screen when its own poll last ran, as
    /// Rune said then. Another window's poll reads it, having no `Tx` of
    /// this window to ask: what the poll reads follows every window's
    /// stored state, so frames that alternate between windows work out the
    /// same reads.
    pub(crate) on_screen: bool,
    /// How many pixels a point had on the window's screen when it last drew;
    /// 0 before its first frame.
    pub(crate) scale: Cell<f32>,
    /// Whether Rune keeps the places of this window's lists for now, because
    /// a page stands where the workspace was.
    pub(crate) scrolls_kept: bool,
    /// What this window's status page shows, for the live poll rather than the draw.
    pub(crate) status_page_sight: Option<crate::source::status_page::Sight>,
    /// The place the window's mount hook last recorded, and which of the
    /// hook's two element keys was in use then. The key flips with each new
    /// place, so Rune mounts the hook again and it records the next one.
    pub(super) history_observed: Shown<(Option<Place>, bool)>,
    /// What this window shows of Magic Context: its project, tab, search,
    /// picks and sight. The replies it shows are shared by every window.
    pub(crate) magic: Shown<MagicView>,
    /// Each pane's cursor, scroll, folds and picks in this window
    /// ([`PaneViews`]). The pages are shared, so another window can show
    /// the same pane; it keeps its own.
    pub(crate) panes: PaneViews,
    /// This window's own editors over the shared drafts, and the widths it
    /// drew its ask and document dialogs at.
    pub(crate) boxes: boxes::Boxes,
    /// Clicks on the app's notifications, left for this window as the one
    /// the person used last. A notification belongs to no window, so its
    /// click opens what it names here, in this window's own poll, and never
    /// in whichever window's frame happened to hear the click.
    pub(crate) notice_clicks: Vec<crate::notifications::Pressed>,
    /// Set when a reply changed the sign-ins panel while this window was
    /// the one used last but another window's frame took the reply: this
    /// window's next poll moves its keyboard to the panel.
    pub(crate) sign_ins_due: bool,
    /// A new recovery key's words while this window's recovery key dialog
    /// shows them. They wipe themselves when they go, which they do as soon
    /// as the dialog moves past them or closes.
    pub(crate) recovery_words: Option<alfonso_core::wire::recovery::Words>,
    /// The least size this window's own poll last asked the system to keep
    /// the window at, and the size it worked that out from before the
    /// screen's room capped it. Read and written only by that poll.
    pub(crate) least_size: Option<LeastSize>,
    pub(crate) native_dark: Option<bool>,
    /// How many times this window switched the Analytics tab itself, which
    /// its history counts as steps.
    pub(crate) analytics_switches: u64,
    /// Count each page change or dialog opening. Either cancels a screen
    /// reader action waiting for system confirmation, even if the person
    /// returns to the original page before the answer arrives.
    pub(crate) departures: u64,
    /// The link the pointer rests on in this window, if it rests on one.
    pub(crate) hovered_link: Option<crate::ui::links::Hovered>,
    /// Whether the rail lists sessions here, and the session selected.
    /// Never saved: a window always opens on its Fonsos.
    pub(crate) quick_sessions: Shown<crate::source::quick_sessions::WindowChoice>,
    /// The session the window's quick-session area shows, in the panes it
    /// is drawn in, while it shows one (`source::quick_sessions::area`).
    pub(crate) quick_visit: Shown<Option<crate::source::quick_sessions::area::visit::Visit>>,
    /// What the window draws of that session outside its chat's rows, as
    /// the pass last worked it out (`source::quick_sessions::look`).
    pub(crate) quick_look: Shown<Option<crate::source::quick_sessions::look::QuickLook>>,
}

/// The least size a window was told to keep ([`WindowState::least_size`]).
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct LeastSize {
    /// What the page and the frame round it need, not yet capped.
    pub wanted: [f32; 2],
    /// What the window was told, within the room its screen has.
    pub told: [f32; 2],
}

/// What a window opens with besides its empty view state.
pub(crate) struct Opening {
    /// The page or place it shows first.
    pub view: crate::views::View,
    pub rail_open: bool,
    /// The place rows the rail's line was left at ([`RailSplit::rows`]).
    ///
    /// [`RailSplit::rows`]: crate::rail::split::RailSplit
    pub rail_place_rows: Option<u32>,
    pub rail_list: RailList,
    pub focus: String,
    pub alone: Option<String>,
    /// A run that only looks sends nothing, so its gate authorises nothing.
    pub looks_only: bool,
}

impl WindowState {
    pub(crate) fn new(opening: Opening) -> Self {
        let mut gate = Gate::default();
        if opening.looks_only {
            gate.look_only();
        }
        Self {
            tab_drag: TabDragState::new().into(),
            page_toast: None.into(),
            pages: ShownPages::new(opening.view.id.clone()).into(),
            view: opening.view.into(),
            rail_open: opening.rail_open.into(),
            rail_list: opening.rail_list.into(),
            focus: opening.focus.into(),
            focused_pane: None.into(),
            left_pane: None,
            kept: None,
            status_scene_focus: None.into(),
            status_page_sight: None,
            archive_opened: false.into(),
            start_picker_problem: None.into(),
            pane_letters: false.into(),
            pointer_led: false.into(),
            clicked: false.into(),
            pressed_at: None,
            layout: crate::layout_mode::LayoutMode::default().into(),
            split_rects: HashMap::new().into(),
            gap_hover: None.into(),
            rail_split: crate::rail::split::RailSplit::new(opening.rail_place_rows).into(),
            pane_chats: ShownBy::default(),
            chat_arrivals: HashMap::new(),
            chat_gliding: HashMap::new(),
            chat_ring_positions: crate::chat::ring::Positions::default(),
            chat_detail_open: Shown::default(),
            chat_typing: Shown::default(),
            chat_selected: Shown::default(),
            chat_time_by_key: Shown::default(),
            going: Default::default(),
            stray_draft: TextEdit::new("").into(),
            alone: opening.alone.into(),
            wake_at: None.into(),
            model_clock_at: None.into(),
            gate: gate.into(),
            presses: Presses::default().into(),
            placed: None.into(),
            window_active: false.into(),
            holds: Holds::default().into(),
            holding: None.into(),
            reset_focus_return: None.into(),
            hint_due: Vec::new().into(),
            dialog: None.into(),
            import049: None.into(),
            hire_away: None.into(),
            work_search: Default::default(),
            arrival_read_failure: None,
            covered_dialogs: Vec::new().into(),
            native_pages: Default::default(),
            menu: None.into(),
            rail_panel: Default::default(),
            picker: Default::default(),
            runs_filter: Default::default(),
            pending_command: None.into(),
            notices_panel: Default::default(),
            approvals_panel: Default::default(),
            title_layout: Default::default(),
            composer_mentions: Default::default(),
            composer_commands: Default::default(),
            palette_previews: Default::default(),
            blur_due: false,
            on_screen: false,
            scale: Cell::new(0.),
            scrolls_kept: false,
            history_observed: (None, false).into(),
            magic: MagicView::default().into(),
            panes: PaneViews::default(),
            boxes: boxes::Boxes::default(),
            notice_clicks: Vec::new(),
            sign_ins_due: false,
            recovery_words: None,
            least_size: None,
            native_dark: None,
            analytics_switches: 0,
            departures: 0,
            hovered_link: None,
            // Only a build made with `sessions-preview`, for trying the
            // Sessions list on a real computer, offers it in every window
            // it opens, restored or new; any other build offers it in none.
            quick_sessions: crate::source::quick_sessions::WindowChoice {
                offered: cfg!(feature = "sessions-preview"),
                ..Default::default()
            }
            .into(),
            quick_visit: None.into(),
            quick_look: None.into(),
        }
    }
}

impl WindowState {
    /// Clears what was measured or focused in the page the window showed,
    /// once it shows another.
    pub(crate) fn leave_view(&mut self) {
        self.departures += 1;
        self.work_search.leave();
        // A line about a folder the page couldn't open belongs to the page
        // that showed the button, and must not be waiting on a later visit.
        Shown::apply(&mut self.panes.backup, |backup| backup.open_failure.clear());
        if self.chat_detail_open.is_some() {
            *self.chat_detail_open = None;
        }
        // Another page can number its panes the same way, so what was typed
        // in or selected stays with the page that went.
        if self.chat_typing.is_some() {
            *self.chat_typing = None;
        }
        if self.chat_selected.is_some() {
            *self.chat_selected = None;
        }
        if self.chat_time_by_key.is_some() {
            *self.chat_time_by_key = None;
        }
        *self.focused_pane = None;
        self.left_pane = None;
        self.kept = None;
        *self.pane_letters = false;
        if *self.archive_opened {
            *self.archive_opened = false;
        }
        if self.start_picker_problem.is_some() {
            *self.start_picker_problem = None;
        }
        self.layout.leave_view();
        self.split_rects.clear();
        if self.pages.pane_drag.is_some() || self.pages.gap_drag.is_some() {
            self.pages.pane_drag = None;
            self.pages.gap_drag = None;
        }
        *self.gap_hover = None;
        // The rail's panels belong to the page they were opened over.
        if self.rail_panel.is_open() {
            self.rail_panel.close();
        }
    }
}

#[cfg(test)]
impl WindowState {
    pub(crate) fn cell_versions(
        &self,
        touch: bool,
    ) -> impl IntoIterator<Item = crate::shown_fields::CellVersion> {
        let own = crate::shown_fields::snapshot!(
            WindowState,
            self,
            touch,
            tab_drag,
            page_toast,
            pages,
            view,
            rail_open,
            rail_list,
            focus,
            focused_pane,
            status_scene_focus,
            archive_opened,
            start_picker_problem,
            pane_letters,
            pointer_led,
            clicked,
            layout,
            split_rects,
            gap_hover,
            rail_split,
            pane_chats,
            chat_detail_open,
            chat_typing,
            chat_selected,
            chat_time_by_key,
            going,
            stray_draft,
            alone,
            wake_at,
            model_clock_at,
            gate,
            presses,
            placed,
            window_active,
            holds,
            holding,
            reset_focus_return,
            hint_due,
            dialog,
            import049,
            hire_away,
            covered_dialogs,
            native_pages,
            menu,
            rail_panel,
            picker,
            runs_filter,
            pending_command,
            notices_panel,
            approvals_panel,
            composer_mentions,
            composer_commands,
            palette_previews,
            history_observed,
            magic,
            quick_sessions,
            quick_visit,
            quick_look,
        );
        own.into_iter()
            .chain(self.panes.cell_versions(touch))
            .chain(self.boxes.cell_versions(touch))
    }
}

#[cfg(test)]
mod tests {
    use crate::chat::{chat_ref::ChatRef, composer};

    /// Rune winds a window down after its close hook has run, and asks for
    /// the text of the message box that had the keyboard to end a
    /// composition in it. The window is forgotten by then, and the answer
    /// comes from what it held until the next poll.
    #[test]
    fn a_window_that_just_closed_still_answers_for_its_message_box() {
        let mut rt = crate::screen_tests::window();
        rt.update(|s, _| {
            s.open_test_window("b");
            let b = s.windows.id_of(Some("b"));
            let agent = s.model.agents[0].id.clone();
            composer::draft_field(s, b, ChatRef::Agent(&agent), None).insert("half a sentence");
            crate::placement::forget_window(s, Some("b"));

            assert!(!s.windows.has(b));
            assert!(s.windows.find(b).is_none());
            assert_eq!(s.windows.ids().len(), 1);
            let left = composer::draft_field(s, b, ChatRef::Agent(&agent), None);
            assert_eq!(left.text, "half a sentence");

            s.windows.drop_leaving();
            assert!(s.windows.leaving.is_empty());
        });
    }
}
