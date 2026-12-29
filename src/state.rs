//! Everything the windows show, in one struct: the view reads it and
//! handlers change it. Rune runs the view again after every handler that
//! changed it, so there is no other place state can hide. What each window
//! shows on its own is in [`window::WindowState`]; the rest is shared.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use alfonso_core::chat_levels::ResolvedDetail;
#[cfg(test)]
use alfonso_core::gate::Operation;
use alfonso_core::gate::Press;
use alfonso_core::hold::{TICK, Tick};
use alfonso_core::model::{Agent, Model, Source};
use alfonso_core::wire::Link;
#[cfg(test)]
use alfonso_core::wire::Op;
#[cfg(test)]
use alfonso_core::wire::device_approvals;
use alfonso_core::wire::device_approvals::{Answer, Card, Decision};
use alfonso_core::wire::outbox;
#[cfg(test)]
use alfonso_core::wire::rooms;
use alfonso_core::wire::stop::{self, StopControl};
use alfonso_core::wire::transcript::Key;
use rune::{Tx, Waker};
use rune_kit::Kit;

use crate::chat::{
    self,
    items::{Does, Item},
    levels::{Detail, Kind, Level, Levels, Stretches},
    pane::{Chat, Composer, PaneChat},
    subject::Subject,
};
use crate::creatures::Creatures;
use crate::module_health::recovery;
use crate::palette::Palette;
use crate::shown::{Change, Shown, ShownBy};
use crate::source::{self, Data, Live};
use crate::views::{self, NodeView as _};

pub(crate) mod chat_beside;
mod chat_moves;
mod chat_readers;
pub(crate) mod chat_screens;
pub(crate) mod chat_unsent;
mod chat_wake;
pub(crate) mod chat_writes;
pub(crate) mod magic_context;
mod shown_view;
use chat_wake::ChatWrite;
pub(crate) use shown_view::pick_shows;

/// What the command line asked for, kept here because Rune builds the state
/// with a plain `fn() -> App` that can capture nothing.
pub static OPTIONS: OnceLock<Options> = OnceLock::new();

#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Show the design sample's fleet and default pages, and
    /// connect to nothing: for tests, and for pictures on a computer with no
    /// Subconscious.
    pub sample: bool,
    /// Use a different appearance in the design sample for comparison.
    #[cfg(feature = "tooling")]
    pub sample_appearance: alfonso_core::appearance::Appearance,
    pub frame: Frame,
    /// Show this Alfonso's chat alone, by the Alfonso's name, once the fleet
    /// has it: for a picture of one real chat.
    pub alone: Option<String>,
    /// With `alone`, show this pane of that Alfonso in place of its chat:
    /// for a picture of one real pane.
    pub pane: Option<views::Component>,
    /// The level a chat opens at, where it is not the usual one: for
    /// pictures of a real chat at each level.
    pub level: Option<Level>,
    /// A folder of chat pages saved as Occipital served them. With the sample, the
    /// first Alfonso on the rail has that chat in place of the sample's: a real chat
    /// drawn with no link, the same on every run.
    pub recorded: Option<String>,
    /// A recorded `consent.list_pending` reply whose approval cards the
    /// window shows, for pictures and tests of cards that exist only as
    /// samples. The window can then answer nothing.
    pub approvals: Option<std::path::PathBuf>,
    /// Set only by the live window's lock holder.
    pub(crate) notification_cache: Option<crate::notifications::creature::Cache>,
}

/// Which parts draw the title bar and the open rail.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Frame {
    /// The app's custom frame in `shell.rs`.
    #[default]
    Own,
    /// Rune kit's shell parts (its title bar band, tab strip and sidebar),
    /// in the window's colours. Their sizes are the kit's.
    Kit,
}

/// A wake already set for a reply's next words is kept unless a new one is
/// due this much sooner.
const SOONER: Duration = Duration::from_millis(8);

/// A gap between two panes being dragged: the split it is in, by its path,
/// the gap's place in that split, every child's size when the drag began
/// and the least each may be dragged to, and the layout then, which undo
/// goes back to once the drag ends.
pub struct GapDrag {
    pub path: String,
    pub at: usize,
    pub sizes: Vec<f32>,
    pub least: Vec<f32>,
    pub before: alfonso_core::views::LayoutSnapshot,
}

// Fields kept plain so panes depend on each member, not the entire aggregate:
// | Field | Reason |
// | --- | --- |
// | App::data | Each daemon source has its own cell inside Data. |
// | App::panes | Each pane component has its own cell inside States. |
// | App::picture_decodes | Pending pictures have one tracked cell per image, read by builds that draw that image. |
// | App::pdf | The shared renderer and wake signal carry no display state. Each window's dialog or reader cell tracks its own preview and changes when the poll takes an answer. |
// | Data::map_revisions | Only the poll reads these to compare chat projections; no draw reads them. |
// | Data::map_revision | The poll's serial number for changed context replies. |
// | Data::rendered_avatars | The poll drains completed sets into the creatures cell; draws never read the inbox. |
// | Data::cache_history_answers | The poll drains replies into stored steps after checking which panes are shown; draws never read the inbox. |
// | Data::cache_history_again | The poll's record of whose stored steps couldn't be read and when each is asked for again; no draw reads it. |
// | Data::room_marks | The poll's record of the read positions it asked the rooms to take, and when a failed one goes again; no draw reads it. |
// | Data::links | The account's links for the binding decision; panes read only bindings. |
// | Data::reach | The poll's record of decided Alfonsos, their tasks and chats; no draw reads it. |
// | Data::computer_lists | The poll's record of which lists each paired computer is watched for; draws read only the lists themselves. |
// | Data::computer_id_reads | The poll's record of when it asks which machine each paired computer is; draws read only computer_names. |
// | Data::paired_follows | The poll's record of which paired computer's fleet is watched, over which link; draws read only paired_plans. |
// | Data::hire_follows | What the fleet watches said of new Fonsos whose hire failed at a step; the poll hands it to the hire dialog, which draws its own steps. |
// | Data::quick_sessions | The poll's quick-session engine, driver and the links they read over; draws read only quick_session_rails. |
// | Data::stats_reads | Which computer was asked for its speeds when, and the answers not yet put in words; the pane reads only stats and stats_details. |
// | Data::model_name_reads | The pending catalog read and its deadlines belong to the poll; panes read only model_names. |
// | Data::profile_pending | Only the poll reads whether a profile read is out; no draw reads it. |
// | Data::approval_keys | The driver holds the watches and pending work. ApprovalCells tracks the view revision, pending rows and countdown separately. |
// | Data::profile_restored | The poll's note that the daemon connection was restored, so it reads the level again; no draw reads it. |
// | Data::recognised | Only the poll reads it, to count how long this process has been recognised; no draw does. |
// | Data::sign_ins_transport_epoch | The Sign-ins route compares it with the connection's transport epoch before it sends; no draw reads it. |
// | Data::magic_context_driver | The Magic Context watch, its pending calls and notices belong to the poll; panes read only magic_context. |
// | Data::status_page | The status page's reads, watches and schedule belong to the poll; the page draws only from the cells inside it (list, CPU, starts, provenance, each window's reads). |
// | Data::context_moves | The chats Magic Context reported moved, used only to address reads and watches when they are sent; no draw reads it. |
// | Data::chat_drawn | What the poll makes the panes' rows from; every pane draws rows and words of its own, which are cells. |
// | Data::chat_arrived | The person's messages that a pane still draws as unsent, which the poll adds to the rows; no draw reads it. |
// | Data::chat_told | What reads by name said of messages, until the poll takes it in; no draw reads it. |
// | Data::goes_again | Messages about to leave a second time, which wait for the poll to save their new id first; no draw reads it. |
// | Data::chat_pauses | When a chat may be asked again for a message by name; no draw reads it. |
// | Data::chat_not_deleted | Why a deletion failed, which the poll adds to the message's row; no draw reads it. |
// | Data::chat_words_went | Which messages' words went again already, asked only when Send again is pressed; no draw reads it. |
// | Data::call_cache | Call-reader answers the poll keeps for later steps; a draw reads only the open dialog's own reads. |
// | Data::call_ahead | The poll's two permits for reading calls ahead; no draw reads it. |
// | Data::call_link | The connection number that rules out old replies to an open call's reads; no draw reads it. |
// | Data::call_words | Which views the poll asked for to word the chats' calls, and when one may be asked for again; no draw reads it. |
// | Data::stack_started | How the last start of the service ended, until the poll hands it to the stack driver; no draw reads it. |
// | Data::where_notices | The count of Entorhinal's location notices, which the poll compares to read a followed move again; no draw reads it. |
// | Data::permission_setup_reads | The poll's record of the reads, the press and the watch for Settings' Computer permissions page; draws read only permission_setup. |
// | Data::answer_history_reads | The poll's watch of each paired computer's catalog and of what was answered, for the History tab of Permissions; the tab draws only answer_history. |
// | Data::moved_away_waits | Since when each Fonso's computer looks as if it were off; only the poll reads it, and what lasts goes into Data::moved_away, which draws. |
// | Data::chats_here | The chat each Fonso on screen had here. The poll writes it only while the Fonso is here, and draws ask for it only while Data::moved_away says that it isn't. |
// | Data::permission_reads | The poll's schedule of permission list reads and the revokes on their way; panes draw only the permissions and their removals, and of the paired computers what Data::elsewhere is written for. |
// | App::windows | Each window's state has its own cells inside WindowState. |
// | App::fleet_seen | The poll's note of the fleet list it last checked picks against; no draw reads it. |
// | App::chats_beside | The poll makes rows from it, which panes draw. The one part a row reads itself, a countdown, has its own cell. |
// | App::running_calls | The poll writes the texts, which Rune paints by themselves; a draw only takes a handle to one. |
// | App::chat_screens | What the windows' screens said they show of the chats in this poll; no draw reads it. |
// | App::chat_wakes | A pending clear delays an authorized message; only the poll reads its reply and deadline. |
// | App::screen_reader | Only the initiating handler and the poll use the outstanding computer check. |
// | App::built_model | What the last model was built from and the parts it shares with the next; only the poll reads it. |
// | App::chat_moves | Only the poll and close handler use the retry deadline and pending save; panes draw the messages from the outbox. |
// | App::window_starts | When each window's clock started, for the times the poll and the press handlers compare across windows; no draw reads it. |
// | App::saves | The queues of the files the app writes; no draw reads them. |
// | App::clock | Its source and calendar are set when the window opens and never replaced. |
// | App::run | The choice to start a live source does not change after the window opens. |
// | App::appearance_path | Set when the window opens; only the local save handler reads it. |
// | App::input_path | Set when the window opens; only the local save handler reads it. |
// | App::microphones | How the Microphone menu lists devices, set when the window opens; only that menu's press calls it. |
// | App::interrupts | Stops waiting for their message to be taken; only the poll reads them. |
// | App::brain_device | Rune's compositor marks it outside any handler when the graphics device is lost or draws again, and asks for a frame when one comes back; the status page reads it as it lays out. |
// | App::doctor_check | The check's inbox and its child's handle; the poll drains it into Data::doctor, which the window draws. |
// | App::doctor_recording | The recording a scene or test hands to the next opening; taken when the doctor opens and never drawn. |
// | App::setup_run | The setup run's inbox and its child's input; the poll drains it into Data::setup, which the setup sheet draws. |
// | App::setup_recording | The recording a scene or test hands to the next setup start; taken when setup starts and never drawn. |
// | App::update_run | The update's inbox and the poll's own records of it; the poll drains it into Data::update and Data::update_outside, which the dialog and the bars draw. |
// | App::main_computer_run | The inbox of the program that joins this computer to another, its input, and the note as last kept; the Computers place's poll drains it into Data::main_computer, which the place draws. |
// | App::service | The service status read's and start's inbox; the poll drains it into Data::stack, which the no-link notice draws. |
// | App::unfinished | The inbox of the read of what a setup left undone; the poll drains it into Data::unfinished, which Settings' Setup page and Setup's last page draw. |
// | App::spare_editor | The throwaway editor an edit handler hands Rune once its field has gone; nothing reads it. |
// | App::cache_reads | The Cache panes' reason-read plan, kept between polls so an unchanged poll does no work; only the poll reads it, and the panes draw Data::cache_why. |
// | App::approvals_under_way | The file of approvals whose second write isn't over, and which lists of cards were looked through for them; the poll gives them back to the dialog and the card drivers, whose own cells are drawn. |
// | App::open_failures | The background open requests' press counter and inbox; the window's poll drains it into the Shown state of each dialog or pane that shows the result. |
pub struct App {
    run: crate::instance::Run,
    pub(crate) clock: crate::scene_clock::Clock,
    pub palette: Shown<Palette>,
    /// Rune's kit in the palette's colours, for the kit's parts.
    pub kit: Shown<Kit>,
    pub(crate) appearance: Shown<alfonso_core::appearance::Appearance>,
    /// Rune first reports the system appearance when the window mounts.
    pub(crate) first_appearance: Shown<bool>,
    appearance_path: Option<std::path::PathBuf>,
    /// What each key that sends from a chat's message box does while a
    /// reply runs, and the microphone voice input records from.
    pub(crate) input: Shown<alfonso_core::input::Input>,
    input_path: Option<std::path::PathBuf>,
    /// Lists the computer's microphones by name. A test gives its own list,
    /// so no test asks the system's audio service.
    pub(crate) microphones: fn() -> Vec<String>,
    /// Each message box's voice message while it records or turns into
    /// text, and what voice input knows of the Alfonsos and routing.
    pub(crate) voice: Shown<crate::voice::Voice>,
    /// Interrupts whose message went out and whose stop waits until
    /// Occipital has taken the message.
    interrupts: Vec<interrupt::Pending>,
    pub frame: Shown<Frame>,
    /// What each window shows on its own.
    pub windows: window::Windows,
    pub model: ShownBy<Option<String>, Model>,
    /// What the live model was last built from, and what of it is kept for
    /// the next. Only the poll reads it.
    built_model: source::Built,
    /// The person's pages, then the places, in the order they are reached,
    /// with the counters that give each new page and pane an id never used
    /// before. Every window shows these; which one each shows, and what it
    /// picked on them, is in its [`window::WindowState::pages`].
    pub(crate) pages: Shown<alfonso_core::views::Pages>,
    /// The window's saved pages.
    pub(crate) views_file: Shown<views::ViewsFile>,
    pub(crate) window_place: Shown<crate::placement::WindowFile>,
    pub(crate) drafts: Shown<crate::drafts::DraftsFile>,
    chat_moves: chat_moves::Moves,
    /// Writes the app's own files away from the window's thread.
    pub(crate) saves: crate::snapshot_writer::Saves,
    pub(crate) approvals_under_way: crate::approvals_under_way::State,
    pub(crate) reset_files: Shown<Option<alfonso_core::wire::saved_reset::ResetFiles>>,
    #[cfg(test)]
    pub(crate) place_write_calls: Option<source::place_writes::Calls>,
    #[cfg(test)]
    pub(crate) computer_call: Option<source::computer_actions::Calls>,
    #[cfg(test)]
    pub(crate) computer_subscription: Option<source::computer_actions::Subscriptions>,
    /// What Subconscious's modules have said so far, and the link to it.
    /// The model is built from this whenever it changes. Keep this and the
    /// pane states on the heap: nested window constructors pass the app
    /// by value and can keep several copies on the stack in debug builds.
    pub data: Box<Data>,
    /// The Cache panes' reason reads, planned once per change of what they
    /// measured (see `source::cache_reads::poll`).
    pub(crate) cache_reads: alfonso_core::panes::cache::ReadPlan,
    pub(crate) settings_reads: Shown<source::settings_reads::Driver>,
    pub(crate) settings_waiting: Shown<source::settings_waiting::Driver>,
    pub(crate) settings_approval: Shown<source::settings_approval::Driver>,
    pub(crate) settings_safety: Shown<source::settings_safety::Driver>,
    /// The reads for a program being set up in Install MCP server.
    pub(crate) program_reads: Shown<source::connections::add_server::stdio::Driver>,
    /// The running connection. None for the design sample, which connects
    /// to nothing.
    pub(crate) live: Shown<Option<Live>>,
    pub(crate) screen_reader: source::screen_reader::Checks,
    /// A scene for screenshots can show the startup notice without connecting.
    pub(crate) connection_scene: Shown<bool>,
    /// The command that trusts the running build, for the page shown where
    /// Subconscious doesn't recognise it.
    pub(crate) trust_command: Shown<crate::module_health::recovery::TrustCommand>,
    pub creatures: Shown<Creatures>,
    /// The Getting started page a named scene shows as the whole window,
    /// by its key; the app's controls never set it. A build without scenes
    /// never reads it.
    #[cfg_attr(not(any(feature = "tooling", test)), allow(dead_code))]
    pub(crate) getting_started: Shown<Option<&'static str>>,
    pub chat_files: Shown<chat::files::Files>,
    /// The renderer every PDF preview shares (`state/pdf.rs`).
    pub(crate) pdf: pdf::Pdf,
    pub(crate) picture_decodes: crate::pictures::Decodes,
    /// The chats this window holds, by Alfonso id or run transcript identity.
    pub chats: ShownBy<String, HashMap<String, Chat>>,
    /// The run, step and work transcripts some window shows; each one's
    /// chat is let go once no window does.
    /// What every window shows of the chats that are read as one list.
    pub(crate) chat_screens: chat_screens::ChatScreens,
    /// What the app knows of them beside their lists.
    pub(crate) chats_beside: chat_beside::ChatsBeside,
    pub(crate) running_calls: running_calls::RunningCalls,
    /// Unsent words, files and editor state stay with the Alfonso, not the reader.
    pub(crate) chat_composers: ShownBy<String, HashMap<String, Composer>>,
    chat_looks: ShownBy<String, HashMap<String, ChatLook>>,
    pub(crate) chat_levels: Shown<Levels>,
    pub(crate) chat_levels_file: Shown<crate::chat::settings::File>,
    /// Immutable send attempts handed over instead of connecting in window tests.
    #[cfg(test)]
    pub chat_sends: Option<Vec<outbox::Sent>>,
    /// What the drafts file held on disk as each of those attempts left.
    #[cfg(test)]
    pub chat_sends_on_disk: Vec<serde_json::Value>,
    #[cfg(test)]
    pub chat_send_operations: Vec<Operation>,
    #[cfg(test)]
    pub chat_stop_operations: Vec<Operation>,
    #[cfg(test)]
    pub chat_promotions: Option<Vec<(Operation, String)>>,
    /// Each Fonso's pane draws the sample it was given, also where the Fonso has a
    /// session: for a test of rows that no chat has together.
    #[cfg(test)]
    pub(crate) draws_samples: bool,
    /// Saved widths for the work dialog and the state of its details side.
    pub(crate) work_side: Shown<crate::panes::work_side::Preferences>,
    /// The level a real chat opens at.
    opens_at: Shown<Level>,
    /// Wall time sampled on arrivals and minute ticks for wording in seconds. Only the
    /// worker dialog reads the cell when drawing. A future region that uses it will
    /// rebuild when the sample changes.
    pub(crate) arrival_clock: Shown<i64>,
    #[cfg(test)]
    pub(crate) test_clock: Option<std::rc::Rc<std::cell::Cell<i64>>>,
    /// Compare two layouts of the same state without taking another arrival
    /// or advancing a reply during the forced rebuild.
    #[cfg(test)]
    pub(crate) test_layout_only: bool,
    /// Monotonic time used when a test drives the reveal deadline explicitly.
    #[cfg(test)]
    pub(crate) test_reveal_at: Option<Instant>,
    #[cfg(test)]
    pub(crate) test_poll_waker: Option<Waker>,
    #[cfg(test)]
    pub(crate) conversation_reads: Option<source::conversation_reads::TestReads>,
    #[cfg(test)]
    pub(crate) work_row_reads: Option<source::work_row_reads::TestReads>,
    chat_wakes: Vec<chat_wake::Waiting>,
    /// Each test app starts its own frame clock at zero. Reusing the first
    /// app's origin makes a later app's transport deadlines start in the past.
    #[cfg(test)]
    pub(crate) gate_epoch: Instant,
    /// The window's elapsed frame time, not the time it took to draw them.
    #[cfg(test)]
    pub(crate) gate_clock: f64,
    /// When each window's clock started, on the clock they share.
    pub(crate) window_starts: std::cell::RefCell<crate::shared_clock::Starts>,
    pub(crate) presence: Shown<Option<crate::presence::Look>>,
    pub(crate) notifications: Shown<Option<crate::notifications::Driver>>,
    /// The last permission reported by the desktop notification driver.
    pub(crate) notifications_off: Shown<bool>,
    /// In the room's tests, what stands in for the connection: the requests
    /// that would go out, and their answers.
    #[cfg(test)]
    pub(crate) room_calls: Option<crate::panes::room_posts::Calls>,
    #[cfg(test)]
    pub(crate) room_older_calls: Option<crate::panes::room_posts::Calls>,
    /// The test connection for permission and device-approval calls.
    #[cfg(test)]
    pub(crate) computer_calls: Option<crate::panes::device_approvals::calls::Calls>,
    /// What a press to open a file or folder left when it failed, for the four
    /// places that show the path instead of only logging the failure.
    pub(crate) open_failures: crate::ui::open_failure::Driver,
    /// What the person opened or picked in the panes other than the chat.
    pub panes: Box<crate::panes::States>,
    pub(crate) doctor_check: source::doctor::Driver,
    pub(crate) doctor_recording: Option<(source::doctor::Recording, i64)>,
    pub(crate) setup_run: source::setup::Driver,
    pub(crate) setup_recording: Option<source::setup::Recording>,
    pub(crate) update_run: source::update::Driver,
    pub(crate) main_computer_run: source::main_computer::Driver,
    pub(crate) service: source::stack::Driver,
    pub(crate) unfinished: source::unfinished::Driver,
    /// The restart into a waiting version, and what the status bar says
    /// after one.
    pub(crate) app_update: Shown<source::app_update::State>,
    /// CortexKit's service restarted and no longer recognises this copy, and
    /// how far opening Alfonso again is.
    pub(crate) restarted: Shown<recovery::restarted::Restarted>,
    /// How long there has been no connection to CortexKit, and what the
    /// window makes of it.
    pub(crate) outage: Shown<crate::module_health::no_link::Absence>,
    /// What a text field's edit handler hands Rune once the field has gone
    /// ([`App::editor_or_spare`]).
    spare_editor: rune::TextEdit,
    /// The version of the fleet's identity list the windows' picks were last
    /// checked against ([`App::follow_fleet`]).
    fleet_seen: u64,
    /// Whether a graphics device can draw the status page's brain. Rune's
    /// compositor marks it when the device is lost and when one draws
    /// again; the page lays out without the brain while it can't.
    pub(crate) brain_device: crate::brain::BrainDevice,
    pub(crate) documents: Shown<crate::panes::document::State>,
    /// The small card beside System Settings (`permission_card.rs`).
    pub(crate) permission_card: Shown<crate::permission_card::State>,
    /// Calls a headless window would make to Prefrontal about its notices.
    #[cfg(test)]
    pub notice_calls: Option<source::NoticeCalls>,
    #[cfg(test)]
    _pane_warnings: crate::screen_tests::PaneWarnings,
}

#[cfg(test)]
impl App {
    pub(crate) fn cell_versions(
        &self,
        touch: bool,
    ) -> impl IntoIterator<Item = crate::shown_fields::CellVersion> {
        crate::shown_fields::snapshot!(
            App,
            self,
            touch,
            palette,
            kit,
            appearance,
            first_appearance,
            input,
            voice,
            frame,
            model,
            pages,
            views_file,
            window_place,
            drafts,
            reset_files,
            settings_reads,
            settings_waiting,
            settings_approval,
            settings_safety,
            program_reads,
            live,
            connection_scene,
            trust_command,
            creatures,
            getting_started,
            chat_files,
            chats,
            chat_composers,
            chat_looks,
            chat_levels,
            chat_levels_file,
            work_side,
            opens_at,
            arrival_clock,
            presence,
            notifications,
            notifications_off,
            app_update,
            restarted,
            outage,
            documents,
            permission_card,
        )
    }
}

/// A hold that is on: which one it is to [`Holds`], when it next moves on,
/// and what it does once it has run its course.
struct Holding {
    number: u64,
    /// On the window's clock, in seconds.
    next: f64,
    action: HeldFor,
}

enum HeldFor {
    /// The chat and the run to stop.
    Turn(TurnTarget, Option<StopKey>),
    /// A key set to Interrupt, held in a chat's message box: the run to
    /// stop and the message to send as the next turn.
    Interrupt(interrupt::Held),
    ArchiveTurn {
        target: crate::dialog::details::archive::StopTarget,
        input: crate::dialog::stop_everything::Input,
        deadline: f64,
        deadline_seen_at: Option<f64>,
    },
    /// A hold in an Alfonso's Stop everything or retirement dialog.
    Everything {
        input: crate::dialog::stop_everything::Input,
        retire: Option<alfonso_core::wire::agent_details::Request>,
        deadline: f64,
        /// The clock of the frame that first saw the deadline
        /// ([`wait_past_deadline`]).
        deadline_seen_at: Option<f64>,
    },
    Physical(reset_hold::PhysicalHold),
    Command(command_hold::CommandHold),
}

struct TurnTarget {
    key: Key,
    run: String,
    agent: String,
    place: source::reach::WritePlace,
}

struct StopKey {
    pane: u64,
    agent: String,
}

/// Whether a hold that has reached `deadline` must still wait before it
/// acts. It waits until a frame after the one that first saw the deadline
/// (`seen_at` keeps that frame's clock), and for as long as input is
/// waiting, so that a release, a lost focus or a moved window from the
/// deadline's own frame can still cancel it. Before the deadline it never
/// waits.
///
/// A frame is told by its clock, not by the step running again: Rune can
/// run the app's step several times in one frame, each time with that
/// frame's clock, and a later frame of a window always has a later one.
pub(crate) fn wait_past_deadline(tx: &mut Tx, deadline: f64, seen_at: &mut Option<f64>) -> bool {
    let now = tx.clock();
    if now < deadline {
        return false;
    }
    if now > *seen_at.get_or_insert(now) && !tx.input_waiting() {
        return false;
    }
    tx.wake_after(Duration::ZERO);
    true
}

mod appearance;
mod chat_drafts;
pub(crate) mod command_hold;
mod covered;
mod history_steps;
mod in_sight;
mod in_window;
mod input_settings;
mod interrupt;
mod main_computer;
pub(crate) mod pdf;
mod permissions;
mod reset_hold;
mod room_writes;
mod running_calls;
pub(crate) mod saved_files;
mod spare_editor;
mod subjects;
pub(crate) mod window;
pub(crate) use in_sight::add_new;
pub use in_window::InWindow;
#[cfg(test)]
pub(crate) use window::FIRST;
pub(crate) use window::SCENE;
pub use window::{Which, WindowId};

/// How Stop shows in a chat.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StopLook {
    pub control: Option<StopControl>,
    /// How far the hold on it has come, from 0 to 1, while it is held.
    pub progress: Option<f32>,
    /// How far the hold of a key set to Interrupt has come, from 0 to 1,
    /// while it is held. Stop's look then stands in Send's place.
    pub interrupting: Option<f32>,
    /// Said for a moment after Stop, or a key set to Interrupt, was let go
    /// too soon.
    pub hint: Option<&'static str>,
    /// Why the last stop of this run failed, even if a draft now shows Send.
    pub failed: Option<String>,
    /// The run that a hold on Stop ends.
    pub run: Option<String>,
}

/// Transcript facts a chat draws outside its rows. Gathering them in the
/// poll keeps one Alfonso's message from invalidating every message box.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct ChatLook {
    pub notice: Option<String>,
    pub not_readable: bool,
    /// What stands over the rows: why nothing new comes to a chat that has them from
    /// before, where the person can do something about it, or why the person's own
    /// messages are all there is to see.
    pub trouble: Option<String>,
    pub loading_history: bool,
    /// There is a place to write but not yet a destination for a first send.
    pub draft_only: bool,
    pub stop: StopLook,
    pub steers: bool,
    pub takes_steer: bool,
    pub takes_files: bool,
    /// A reply is running, so each sending key does what its Input setting
    /// says.
    pub running: bool,
    /// The running reply can be stopped from here, so a key set to
    /// Interrupt interrupts rather than queues.
    pub interruptible: bool,
}

/// The built-in sample's chats that its Alfonsos show, the first on the rail the
/// first of these, and so on. The first is the chat the four levels are drawn from;
/// the others each show one kind of thing in all its cases.
const SAMPLE_CHATS: [&str; 6] = ["whole", "arrivals", "asks", "endings", "marks", "quotes"];

/// Follow the chats on screen and the home chats that another pane draws from.
/// The moment the first window state was made, before any deadline a press
/// can set. The core's rules ask whether a deadline (a hint's, an armed
/// control's) is still ahead with an instant; the poll lets go of each one
/// when it passes, so a draw asks as of this moment and shows exactly what
/// is still kept, without reading the clock: Rune keeps a pane whose state
/// did not change without drawing it again, so a draw's own clock would not
/// be read again when the deadline passes.
pub(crate) fn opened() -> Instant {
    static OPENED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *OPENED.get_or_init(Instant::now)
}

impl App {
    pub(crate) fn zone(&self) -> alfonso_core::clock::Zone {
        self.clock.zone()
    }

    pub(crate) fn pin_sample_time(&mut self, at: i64) {
        assert_eq!(self.model.source, Source::Sample);
        self.clock.pin_sample_at(at);
        *self.model = Model::sample(at);
    }

    /// The state a window opens with. A live window fills as Subconscious
    /// answers; until then it has the person's pages and no Alfonsos.
    pub fn new() -> App {
        Self::opening(crate::placement::WindowFile::default())
    }

    pub(crate) fn run(&self) -> crate::instance::Run {
        self.run
    }

    /// Draws this window as the setup program's, for its scenes and tests.
    /// Which program really runs is decided once, from how it is packed.
    #[cfg(any(feature = "tooling", test))]
    pub(crate) fn as_setup_program(&mut self) {
        self.run = self.run.with_setup(true);
    }

    /// Draws a test's window as `run` would start it.
    #[cfg(test)]
    pub(crate) fn set_run(&mut self, run: crate::instance::Run) {
        self.run = run;
    }

    #[cfg(test)]
    pub(crate) fn with_config(
        options: Options,
        config: Option<&std::path::Path>,
        looks_only: bool,
    ) -> App {
        let run = crate::instance::Run::classify(options.sample, looks_only, false, true, false);
        Self::with_clock(options, config, run, run.clock(cfg!(test)))
    }

    pub(crate) fn with_windows(
        options: Options,
        config: Option<&std::path::Path>,
        run: crate::instance::Run,
        clock: crate::scene_clock::Clock,
        mut window_file: crate::placement::WindowFile,
    ) -> App {
        crate::fonts::register_question_serif();
        let looks_only = run.looks_only();
        let config = run.saved_files(config);
        // Fixed before anything can be pressed.
        opened();
        let now = clock.now();
        let saves = crate::snapshot_writer::Saves::default();
        window_file.last_step.wait_for(saves.clone());
        // Check before opening the views file, which may set aside an unreadable file.
        let first_appearance = appearance::starts_with_system(run, config);
        // A picture run changes the page it shows in memory only.
        let (mut views_file, saved) =
            views::ViewsFile::open(config, looks_only || run.draws_pictures());
        views_file.saves = saves.clone();
        let (mut chat_levels_file, chat_levels) = chat::settings::File::open(config);
        chat_levels_file.saves = saves.clone();
        let first_start = saved.is_none();
        let mut pages = alfonso_core::views::Pages::initial(saved);
        // With no views file the rail starts open.
        pages.rail_open |= first_start;
        let model = if options.sample {
            Model::sample(now)
        } else {
            Model::live(now, Vec::new(), HashMap::new())
        };
        let link = if options.sample {
            Link::Unavailable("This window shows the design sample.".into())
        } else {
            Link::Connecting
        };
        let appearance_path = config.map(|folder| folder.join(alfonso_core::appearance::FILE));
        let appearance =
            appearance::initial(&options, appearance_path.as_deref(), run.has_real_window());
        appearance::show_icon(run, &appearance);
        let (palette, kit) =
            appearance::window(&appearance, None).expect("a new window has no previous palette");
        let input_path = config.map(|folder| folder.join(alfonso_core::input::FILE));
        let input = input_settings::initial(&options, input_path.as_deref());
        let mut data = Box::new(Data::new(link));
        let mut approvals_under_way = crate::approvals_under_way::State::default();
        if !looks_only
            && !options.sample
            && !run.draws_pictures()
            && let Some(dir) = config
        {
            data.approval_keys.load_dismissals(dir, now);
            data.approval_keys.load_choice(dir);
            data.approval_keys.load_second_key(dir);
            approvals_under_way = crate::approvals_under_way::State::open(dir, &saves, now);
        }
        let chat_moves = chat_moves::Moves::open(config, &mut data.outbox);
        let mut drafts = crate::drafts::DraftsFile::open(config);
        drafts.saves = saves.clone();
        crate::panes::room_posts::waiting::restore(&mut data, &drafts);
        chat_unsent::restore(&mut data.outbox, &drafts);
        let analytics_file = crate::panes::analytics::load(config, &mut data.analytics);
        *data.seen_reviews = alfonso_core::artifacts_list::SeenReviews::load(config);
        *data.seen_rooms = config
            .and_then(|folder| {
                std::fs::read(folder.join(alfonso_core::panes::rooms::SEEN_FILE)).ok()
            })
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let mut app = App {
            run,
            clock,
            kit: kit.into(),
            palette: palette.into(),
            appearance: appearance.into(),
            first_appearance: first_appearance.into(),
            appearance_path,
            input: input.into(),
            input_path,
            microphones: crate::microphones::list,
            voice: Shown::default(),
            interrupts: Vec::new(),
            frame: options.frame.into(),
            // Each window opens from its saved record, before anything
            // below fills a group: the first window's Alfonso, rail list
            // and picks decide what the groups are filled with. A record
            // without its own rail, rail list or Alfonso takes the views
            // file's.
            windows: crate::windows::restore(
                &mut window_file,
                &pages,
                &data.fleet,
                options.alone.clone(),
                looks_only,
            ),
            model: model.into(),
            built_model: Default::default(),
            pages: pages.into(),
            views_file: views_file.into(),
            window_place: window_file.into(),
            drafts: drafts.into(),
            chat_moves,
            saves,
            approvals_under_way: Default::default(),
            reset_files: config.map(source::place_writes::reset_files).into(),
            #[cfg(test)]
            place_write_calls: None,
            #[cfg(test)]
            computer_call: None,
            #[cfg(test)]
            computer_subscription: None,
            data,
            settings_reads: Default::default(),
            settings_waiting: Default::default(),
            settings_approval: Default::default(),
            settings_safety: Default::default(),
            program_reads: Default::default(),
            live: None.into(),
            screen_reader: Default::default(),
            connection_scene: false.into(),
            trust_command: Default::default(),
            creatures: Creatures::default().into(),
            getting_started: None.into(),
            chat_files: Default::default(),
            pdf: Default::default(),
            picture_decodes: Default::default(),
            #[cfg(test)]
            chat_sends: None,
            #[cfg(test)]
            chat_sends_on_disk: Vec::new(),
            #[cfg(test)]
            chat_send_operations: Vec::new(),
            #[cfg(test)]
            chat_stop_operations: Vec::new(),
            #[cfg(test)]
            chat_promotions: None,
            #[cfg(test)]
            draws_samples: false,
            chats: ShownBy::default(),
            chat_composers: ShownBy::default(),
            chat_looks: ShownBy::default(),
            chat_screens: Default::default(),
            chats_beside: Default::default(),
            running_calls: Default::default(),
            chat_levels: chat_levels.into(),
            chat_levels_file: chat_levels_file.into(),
            work_side: crate::panes::work_side::Preferences::load(config).into(),
            // A chat opens showing its messages and, between them, one line
            // for each stretch of work.
            opens_at: options.level.unwrap_or(Level::Activity).into(),
            arrival_clock: now.into(),
            #[cfg(test)]
            test_clock: None,
            #[cfg(test)]
            test_layout_only: false,
            #[cfg(test)]
            test_reveal_at: None,
            #[cfg(test)]
            test_poll_waker: None,
            #[cfg(test)]
            conversation_reads: None,
            #[cfg(test)]
            work_row_reads: None,
            chat_wakes: Vec::new(),
            #[cfg(test)]
            gate_epoch: Instant::now(),
            #[cfg(test)]
            gate_clock: 0.,
            window_starts: Default::default(),
            presence: None.into(),
            notifications: None.into(),
            notifications_off: false.into(),
            #[cfg(test)]
            room_calls: None,
            #[cfg(test)]
            room_older_calls: None,
            #[cfg(test)]
            computer_calls: None,
            open_failures: Default::default(),
            panes: Box::default(),
            cache_reads: Default::default(),
            doctor_check: Default::default(),
            doctor_recording: None,
            setup_run: Default::default(),
            setup_recording: None,
            update_run: Default::default(),
            main_computer_run: Default::default(),
            service: Default::default(),
            unfinished: Default::default(),
            app_update: source::app_update::State::opened(run).into(),
            restarted: Default::default(),
            outage: Default::default(),
            spare_editor: rune::TextEdit::default(),
            fleet_seen: 0,
            brain_device: Default::default(),
            documents: crate::panes::document::State::load(config).into(),
            permission_card: Default::default(),
            #[cfg(test)]
            notice_calls: None,
            #[cfg(test)]
            _pane_warnings: crate::screen_tests::PaneWarnings::new(),
        };
        if !looks_only {
            app.panes.analytics.choices_file = analytics_file;
            app.panes.needs.settings_file =
                config.map(|folder| folder.join(alfonso_core::panes::needs::SETTINGS_FILE));
        }
        app.panes.needs.load(config);
        app.panes.ask_dialog.load(config);
        approvals_under_way.hand_to(&mut app);
        if crate::panes::analytics::opens_on_runs(&app) {
            crate::panes::analytics::open_on_runs(&mut app);
        }
        // Each window's copy of its page shows its restored picks and tabs.
        app.refresh_views();
        app.keep_focus();
        app.fill_groups();
        if options.sample {
            app.fill_sample_chats();
            if let Some(folder) = &options.recorded {
                #[cfg(any(test, feature = "tooling"))]
                app.fill_recorded_chat(std::path::Path::new(folder));
                #[cfg(not(any(test, feature = "tooling")))]
                eprintln!("{folder}: this build shows no saved chats");
            }
            if let Some(path) = &options.approvals
                && let Err(error) = app.hold_recorded_approvals(path)
            {
                eprintln!("{error}");
            }
        }
        app
    }

    /// Puts a recorded page of approval cards where the live feed puts its
    /// own, read with the same reader, so the Approvals list and the dialog
    /// draw them as they would live. A card the reader refuses is named on
    /// stderr and left out; a page's continuation is not followed. From
    /// here on the window only looks: this turns the input gate's look-only
    /// mode on and nothing turns it off.
    pub(crate) fn hold_recorded_approvals(&mut self, path: &std::path::Path) -> Result<(), String> {
        use alfonso_core::wire::consent::{self, Update};

        let bytes = std::fs::read(path).map_err(|error| {
            format!(
                "Could not read recorded approvals {}: {error}",
                path.display()
            )
        })?;
        let (cards, next, unreadable) = consent::page(&bytes).map_err(|error| {
            format!(
                "Could not decode recorded approvals {}: {error}",
                path.display()
            )
        })?;
        for line in unreadable {
            eprintln!("recorded approvals: skipped {line}");
        }
        if next.is_some() {
            eprintln!("recorded approvals: ignored the continuation; a picture shows one page");
        }
        // A recorded card is only a picture of a question. Its id might now
        // refer to a different live question, so never send an answer for it.
        for window in self.windows.iter_mut() {
            window.gate.look_only();
        }
        self.data.approvals.apply(Update::All(cards));
        self.model.asks = source::model(&self.data, self.model.now).asks;
        Ok(())
    }

    /// Gives the first Alfonso on the rail the chat saved in `folder`.
    #[cfg(any(test, feature = "tooling"))]
    fn fill_recorded_chat(&mut self, folder: &std::path::Path) {
        let Some(agent) = crate::rail::order(&self.model, None).first().copied() else {
            return;
        };
        let agent = agent.id.clone();
        match chat::live::recorded(folder) {
            Ok(page) => {
                self.hold_saved_chat(&agent, &page);
                let chat = self.saved_chat_of(&agent);
                Shown::apply(&mut self.chats_beside.recorded, |held| held.insert(chat));
            }
            Err(reason) => eprintln!("{reason}"),
        }
    }

    /// The session of the chat that a sample or a test gives `agent`, which has
    /// one from now on. No messages go there.
    pub(crate) fn saved_chat_of(&mut self, agent: &str) -> Key {
        if let Some(chat) = self.data.chat_of(agent) {
            return chat;
        }
        let chat: Key = ("broca".into(), format!("saved:{agent}"));
        let row = serde_json::from_value(serde_json::json!({
            "agentId": agent, "activity": "idle",
            "residence": {"harness": chat.0, "session": chat.1, "state": "active"},
        }));
        let row = row.expect("a row of the fleet reads");
        self.data.residences.rows.insert(agent.to_owned(), row);
        chat
    }

    /// Gives `agent` the chat of a saved page. It has no clock of its own, so it
    /// reads as on the day its newest message was written: times from that day
    /// alone, others with their day.
    pub(crate) fn hold_saved_chat(&mut self, agent: &str, page: &serde_json::Value) {
        let chat = self.saved_chat_of(agent);
        let messages = page["messages"].as_array().into_iter().flatten();
        let newest = messages.filter_map(|m| m["createdAtMs"].as_i64()).max();
        let sample = source::chat_list::Sample::of_page(page);
        self.data.hold_chat_list(&chat, &sample);
        self.chats_beside.days.insert(chat, newest.unwrap_or(0));
    }

    /// Gives the design sample's Alfonsos its chats.
    fn fill_sample_chats(&mut self) {
        let agents: Vec<String> = crate::rail::order(&self.model, None)
            .into_iter()
            .map(|agent| agent.id.clone())
            .collect();
        for (agent, state) in agents.into_iter().zip(SAMPLE_CHATS) {
            match chat::sample::named(state) {
                Ok(design) => {
                    // A sample state that gives no level is drawn there with everything it holds,
                    // which is the fullest level.
                    let level = design.level.unwrap_or(Level::Everything);
                    let chat = Chat::from_sample(design, level);
                    self.put_chat(&agent, chat);
                }
                Err(reason) => eprintln!("{reason}"),
            }
        }
    }

    /// Shows the chat of `agent` in a view of its own, beside the collapsed
    /// rail: one chat pane and nothing else, for pictures.
    pub fn show_alone(&mut self, agent: String) {
        self.show_pane_alone(agent, views::Component::Chat);
    }

    /// Shows `agent`'s pane of `component` in a view of its own, beside the
    /// collapsed rail and with nothing else, for pictures.
    /// Scenes and tests set this up before any other window exists, so it
    /// acts on the first window.
    pub fn show_pane_alone(&mut self, agent: String, component: views::Component) {
        self.show_pane_alone_in(self.windows.first_id(), agent, component);
    }

    /// [`Self::show_pane_alone`] in the window that asked for it.
    fn show_pane_alone_in(&mut self, window: WindowId, agent: String, component: views::Component) {
        *self.windows.get_mut(window).rail_open = false;
        // The commands that name an Alfonso (its model, Stop everything)
        // follow the one in focus, which a pane moves only when it takes the
        // keyboard. A picture taken before any key must name this one.
        *self.windows.get_mut(window).focus = agent.clone();
        let id = self.view_of(window).id.clone();
        self.edit_page(window, &id, false, |page| {
            page.edit_root(|root| {
                *root = views::Node::Group {
                    id: 1,
                    agent,
                    root: Box::new(views::Node::pane(2, component)),
                }
            });
            Some(())
        });
    }

    pub(crate) fn put_chat(&mut self, key: &str, chat: Chat) {
        self.keep_composer(key);
        ShownBy::apply_key(&mut self.chats, key, |store| {
            store.insert(key.to_owned(), chat);
            true
        });
    }

    fn keep_composer(&mut self, key: &str) {
        if !self.chat_composers.contains_key(key) && self.model.agent(key).is_some() {
            let draft = self.drafts.get(key).cloned().unwrap_or_default();
            ShownBy::apply_key(&mut self.chat_composers, key, |store| {
                store.insert(key.to_owned(), Composer::new(draft));
                true
            });
        }
    }

    pub(crate) fn composer(&self, agent: &str) -> Option<&Composer> {
        ShownBy::of(&self.chat_composers, agent).get(agent)
    }

    pub(crate) fn has_chat_composer(&self, agent: &str) -> bool {
        // The status bar already observes the chat that installs the composer.
        // Editing its draft does not change whether the box is there.
        ShownBy::peek(&self.chat_composers).contains_key(agent)
    }

    pub(crate) fn chat_look(&self, agent: &str) -> Option<&ChatLook> {
        ShownBy::of(&self.chat_looks, agent).get(agent)
    }

    fn sync_chat_looks(&mut self, which: impl Which) -> bool {
        let subjects: HashSet<_> = self
            .windows
            .ids()
            .into_iter()
            .flat_map(|window| self.shown_chat_panes(window))
            .map(|(_, subject, _)| subject.to_owned())
            .collect();
        let mut any = false;
        for agent in subjects {
            let key = self.data.chat_of(&agent);
            self.keep_composer(&agent);
            let look = match &key {
                Some(key) => self.list_look(which, &agent, key),
                None => self.look_without_a_chat(which, &agent),
            };
            ShownBy::apply_key(&mut self.chat_looks, &agent, |store| {
                if store.get(&agent) == Some(&look) {
                    return false;
                }
                store.insert(agent.clone(), look);
                any = true;
                true
            });
        }
        any
    }

    /// How the chat of a Fonso without a session looks: one of the design's
    /// samples, or none at all.
    fn look_without_a_chat(&self, which: impl Which, agent: &str) -> ChatLook {
        let has_rows = self.chats.get(agent).is_some_and(Chat::has_items);
        let notice = if has_rows {
            None
        } else if let Some(away) = self.data.moved_away(agent) {
            Some(away.in_a_pane())
        } else if self.sample() {
            Some("The design has no chat for this Fonso.".to_owned())
        } else {
            Some(chat_writes::NO_SESSION.to_owned())
        };
        ChatLook {
            notice,
            not_readable: false,
            trouble: None,
            loading_history: false,
            draft_only: self.first_message_waits(agent, None),
            stop: self.stop_look(which, agent),
            steers: false,
            takes_steer: false,
            takes_files: chat::files::target(&self.data, agent).takes_files(),
            running: false,
            interruptible: self.interruptible(agent).is_some(),
        }
    }

    /// How the chat `key` of `agent` looks beside its rows.
    fn list_look(&self, which: impl Which, agent: &str, key: &Key) -> ChatLook {
        use alfonso_chat::list::{screens::Reading, shown::Edge, words};
        use alfonso_core::wire::transcript::Readable;
        let follow = self.data.held_chat_list(key);
        let refused = follow.and_then(|follow| follow.refused());
        let not_readable = refused.is_some_and(words::is_forbidden);
        let own = Reading::own(key);
        let has_rows = self.data.chat_drawn.things(&own).next().is_some();
        let now = self.data.chat_now(key);
        let said = refused.and_then(|_| self.data.chat_list_words(key));
        let still = || self.data.chat_still_words(key);
        let readable = self.data.fonso_readable(agent, key);
        // Why nothing of the chat itself is there.
        let edge = self.data.chat_drawn.edge_above(&own).unwrap_or_default();
        let nothing = || {
            let waits = match readable {
                Readable::Unrecorded => Some("This chat hasn\u{2019}t started yet."),
                other => other.waiting(),
            };
            let words = waits.map(str::to_owned);
            let words = words.or_else(|| self.data.chat_list_words(key));
            words.unwrap_or_else(|| match edge {
                Edge::Whole => "No messages yet.".to_owned(),
                _ => "Reading the chat…".to_owned(),
            })
        };
        let away = self.data.moved_away(agent);
        let notice = if not_readable {
            said.clone()
        } else {
            let nothing = || away.map_or_else(nothing, |away| away.in_a_pane());
            (!has_rows).then(nothing)
        };
        // Rows that stand there before anything was read are the person's own
        // messages. Without a word over them the chat would look empty and new.
        let trouble = said.or_else(|| (edge == Edge::Unknown).then(nothing));
        let shows = self
            .chats_beside
            .of(&own)
            .is_some_and(|beside| beside.shows);
        ChatLook {
            notice,
            not_readable,
            // The notice under the chat says why nothing new comes to it.
            trouble: (trouble.or_else(still))
                .filter(|_| has_rows && !not_readable && away.is_none()),
            loading_history: now.as_ref().is_some_and(|now| now.intake) && !shows,
            draft_only: self.first_message_waits(agent, Some(key)),
            stop: self.stop_look(which, agent),
            steers: now.as_ref().is_some_and(|now| now.steers()),
            takes_steer: now.as_ref().is_some_and(|now| now.takes_steer()),
            takes_files: chat::files::target(&self.data, agent).takes_files(),
            running: now.as_ref().is_some_and(|now| now.busy()),
            interruptible: self.interruptible(agent).is_some(),
        }
    }

    pub(crate) fn composer_mut(&mut self, agent: &str) -> Option<&mut Composer> {
        Self::composer_entry(&mut self.chat_composers, agent)
    }

    pub(crate) fn composer_entry<'a>(
        composers: &'a mut ShownBy<String, HashMap<String, Composer>>,
        agent: &str,
    ) -> Option<&'a mut Composer> {
        ShownBy::apply_key(composers, agent, |store| store.contains_key(agent));
        ShownBy::quiet(composers).get_mut(agent)
    }

    pub(crate) fn held_chat(&self, agent: &str) -> Option<&Chat> {
        ShownBy::of(&self.chats, agent).get(agent)
    }

    pub(crate) fn saved_chat_detail(&self, which: impl Which, pane: u64) -> Detail {
        self.view_of(which)
            .root
            .chat_detail(pane)
            .unwrap_or_default()
    }

    pub(crate) fn set_chat_level(&mut self, which: impl Which, pane: u64, level: Option<Level>) {
        self.set_chat_detail(
            which,
            pane,
            Detail {
                level,
                ..self.saved_chat_detail(which, pane)
            },
        );
    }

    /// Sets the detail of chat pane `pane` on the page the window `which`
    /// shows. The detail is the pane's own setting, shared by every window
    /// showing the page, so each window's reader for the pane follows it,
    /// keeping its own place in the chat.
    pub(crate) fn set_chat_detail(&mut self, which: impl Which, pane: u64, detail: Detail) {
        let id = self.view_of(which).id.clone();
        let before = self.view_of(which).root.chat_detail(pane);
        let would_change = before.unwrap_or_default() != detail;
        if would_change
            && self
                .edit_page(which, &id, false, |page| {
                    page.edit_root(|root| root.set_chat_detail(pane, detail))
                        .then_some(())
                })
                .is_some()
        {
            if before.and_then(|detail| detail.level) != detail.level {
                // Whether some pane hides the work decides whether the poll
                // works out the words of the line at the chat's end.
                self.wake_for_poll();
            }
            self.sync_all_chat_panes();
            crate::pages::save(self);
        }
    }

    /// Chooses a level for the visible panes of a recorded or sample chat,
    /// in the window `which`.
    pub fn chat_pick(&mut self, which: impl Which, agent: &str, level: Level) {
        let panes: Vec<_> = self
            .shown_chat_panes(which)
            .into_iter()
            .filter(|(_, subject, _)| *subject == agent)
            .map(|(pane, _, detail)| (pane, detail.unwrap_or_default()))
            .collect();
        for (pane, detail) in panes {
            self.set_chat_detail(
                which,
                pane,
                Detail {
                    level: Some(level),
                    ..detail
                },
            );
        }
    }

    /// Records the rows in sight in the window `which` and wakes the poll to
    /// start any read due.
    pub fn chat_saw(
        &mut self,
        which: impl Which,
        pane: u64,
        subject: &Subject,
        visible: Range<usize>,
    ) {
        // Chat rows and the composer draw the projected chat and draft, not
        // the visible range or the retry counters it resets.
        if self.note_in_chat_reader(which, pane, subject.key(), |chat| {
            !chat.sees(&visible) && chat.saw(visible)
        }) {
            self.wake_for_poll();
        }
    }

    /// The calls that name a view in the stretch lines each window on
    /// screen shows in sight, by chat, each once. A hidden window, and one
    /// that only looks, has its lines read for nothing
    /// ([`source::call_words`]).
    pub(crate) fn call_lines_in_sight(
        &self,
    ) -> Vec<(Key, Vec<std::sync::Arc<crate::chat::items::Pinned>>)> {
        let mut lines: Vec<(Key, Vec<std::sync::Arc<crate::chat::items::Pinned>>)> = Vec::new();
        for which in self.windows.ids() {
            let window = self.windows.get(which);
            if !window.on_screen || window.gate.looks_only() {
                continue;
            }
            let quick = self.shown_quick_chats(which).into_iter();
            let quick = quick.map(|(subject, chat)| (subject, chat.listed()));
            for (subject, key) in self.shown_chats(which).into_iter().chain(quick) {
                let name = subject.key();
                let readers = ShownBy::peek(&window.pane_chats)
                    .iter()
                    .filter(|((_, _, of), reader)| of == name && reader.listed().is_some())
                    .filter_map(|((_, pane, of), reader)| {
                        let parts = self.chat_parts(which, *pane, of)?;
                        Some(reader.lines_in_sight(&parts))
                    })
                    .flatten();
                let at = match lines.iter().position(|(held, _)| *held == key) {
                    Some(at) => at,
                    None => {
                        lines.push((key, Vec::new()));
                        lines.len() - 1
                    }
                };
                for call in readers {
                    if !lines[at].1.iter().any(|held| held.key == call.key) {
                        lines[at].1.push(call);
                    }
                }
            }
        }
        lines.retain(|(_, calls)| !calls.is_empty());
        lines
    }

    /// Reads the exact message `id` of chat `key` for a step the person
    /// opened, where the data layer says the held copy isn't whole. `around`
    /// names the part of the chat the step is held in.
    pub(crate) fn read_step_exact(
        &mut self,
        key: &Key,
        around: &source::chat_messages::Around,
        id: &str,
    ) {
        source::exact_reads::read(self.live.as_ref(), &mut self.data, (key, around), id);
    }

    /// Has the app polled again. A draw can bring into sight something
    /// that needs a read (rows that want a name, a pane grown tall enough
    /// to list more) when no other frame is due, and reads start from the
    /// poll, never from a draw.
    pub(crate) fn wake_for_poll(&self) {
        if let Some(wake) = self.poll_waker() {
            wake();
        }
    }

    /// The same wake for geometry reported after the immutable view returns.
    pub(crate) fn poll_waker(&self) -> Option<Waker> {
        #[cfg(test)]
        if let Some(wake) = &self.test_poll_waker {
            return Some(wake.clone());
        }
        self.live.as_ref().map(Live::poll_waker)
    }

    /// Sends `send` about ask `id` through the connection to the computer
    /// that listed it, if there is one. False when there is no link, and
    /// nothing left. The caller has taken the press through the input gate.
    pub(crate) fn send_ask(
        &mut self,
        id: &str,
        sent: source::AskSend,
        send: alfonso_core::wire::asks::PhotoSend,
    ) -> bool {
        self.live
            .as_ref()
            .is_some_and(|live| live.send_ask(&mut self.data, id, sent, send))
    }

    /// Keeps question `ask` for later, or stops keeping it, through the
    /// connection to the computer that listed it, if there is one. False
    /// when there is no link, and nothing left. The caller has taken the
    /// press through the input gate.
    pub(crate) fn keep_for_later(
        &mut self,
        ask: String,
        keep: alfonso_core::wire::ask_keep::Keep,
    ) -> bool {
        self.live
            .as_ref()
            .is_some_and(|live| live.keep_for_later(&mut self.data, ask, keep))
    }

    /// Sends the core round over the connection to the computer `place`.
    /// Its press has passed the input gate.
    pub(crate) fn send_document_notes(
        &mut self,
        key: String,
        round: alfonso_core::wire::notes::Round,
        place: &source::reach::WritePlace,
    ) -> bool {
        let kept = self.drafts.queued();
        self.live
            .as_ref()
            .is_some_and(|live| live.send_document_notes(&mut self.data, (key, round), place, kept))
    }

    /// Sends the approved choice through the connection to the computer
    /// whose list holds the card, if there is one. The caller has taken the
    /// person's press through the input gate.
    pub(crate) fn send_approval(
        &mut self,
        request: std::sync::Arc<alfonso_core::wire::consent::AnswerRequest>,
    ) -> bool {
        self.live
            .as_ref()
            .is_some_and(|live| live.send_approval(&mut self.data, request))
    }

    /// Whether a vault write can leave through the live connection.
    pub(crate) fn vault_link(&self) -> bool {
        self.live.as_ref().is_some_and(source::Live::has_consumer)
    }

    /// Runs a vault grant from a press that passed the input gate and has
    /// a live connection, as checked by the caller.
    pub(crate) fn send_vault(&self, answer: alfonso_core::wire::vault_answer::VaultAnswer) {
        self.live
            .as_ref()
            .expect("checked the vault link")
            .send_vault(answer);
    }

    /// Hands `text` to `agent`'s chat, or shows it as not sent where there
    /// is nowhere to send it. The caller has taken the press through the
    /// input gate. Returns the id the message goes out under, when it goes
    /// out.
    fn send_words(
        &mut self,
        agent: &str,
        key: Option<Key>,
        text: String,
        files: Vec<alfonso_core::attachments::Staged>,
        steer: bool,
        wake: Option<Instant>,
    ) -> Option<String> {
        #[cfg(test)]
        let has_source = self.live.is_some() || self.chat_sends.is_some();
        #[cfg(not(test))]
        let has_source = self.live.is_some();
        let moving = self.data.outbox.has_move_queue(agent);
        match (has_source, key) {
            // Until the holder's link answers, the draft can become an
            // editable bubble but must not be sent to this computer.
            (true, key) if self.data.waiting_to_write(agent) => {
                let mut sent = match &key {
                    Some(key) => outbox::new_sent(
                        agent,
                        key,
                        text,
                        files,
                        now_ms(),
                        steer,
                        self.data.chat_stands(agent, key),
                    ),
                    None => outbox::refused(agent, text, files, "", now_ms()),
                };
                sent.state = outbox::SendState::Elsewhere;
                self.data.outbox.sent.push(sent);
                None
            }
            (true, key) if moving || key.is_some() => {
                let key = key.unwrap_or_default();
                let runner = self.data.chat_runner(agent, &key);
                let attachment_model = if files.is_empty() {
                    None
                } else {
                    crate::chat::files::attachment_model(self, agent)
                };
                let sent = outbox::new_sent(
                    agent,
                    &key,
                    text,
                    files,
                    now_ms(),
                    steer,
                    self.data.chat_stands(agent, &key),
                )
                .with_runner(runner.as_deref())
                .with_attachment_model(attachment_model);
                let place = self.data.write_place(agent);
                let sent = sent.to_computer(place.fingerprint(), place.number());
                let id = sent.id.clone();
                self.data.outbox.enqueue(sent);
                self.dispatch_after_wake(agent, wake, ChatWrite::Send(id.clone()));
                Some(id)
            }
            (true, _) => {
                self.data.outbox.sent.push(outbox::refused(
                    agent,
                    text,
                    files,
                    concat!(
                        alfonso_core::module_name!(PREFRONTAL),
                        " does not know this Fonso's session"
                    ),
                    now_ms(),
                ));
                None
            }
            (false, _) => {
                self.data.outbox.sent.push(outbox::refused(
                    agent,
                    text,
                    files,
                    "this is sample data, so nothing is sent",
                    now_ms(),
                ));
                None
            }
        }
    }

    /// Hands over the oldest ready message after its press took the gate.
    /// A press on Send again that picks up a refused placement goes only
    /// while the message, its chat and Occipital's hold on its uploads are
    /// still as the press found them; otherwise it is taken back.
    fn dispatch_chat(&mut self, id: &str) {
        if let Some(sent) = self.data.outbox.sent.iter().find(|sent| sent.id == id)
            && sent.resuming_placement()
            && !(sent.resume_holds(self.clock.now()) && self.data.placement_destination(sent))
        {
            crate::shown::Shown::apply(&mut self.data.outbox, |held| held.abort_resume(id));
            return;
        }
        #[cfg(test)]
        if let Some(sends) = &mut self.chat_sends {
            sends.extend(self.data.outbox.get(id));
            self.chat_sends_on_disk.push(self.drafts.on_disk());
            return;
        }
        if let Some(live) = &*self.live {
            live.dispatch(&mut self.data, id, self.drafts.queued());
        }
    }

    /// Sends the answer once after the dialog has passed the input gate.
    /// The dialog gets its own reply, or none if there is no connection.
    pub(crate) fn answer_device(
        &mut self,
        card: Card,
        decision: Decision,
        code: Option<String>,
    ) -> Option<tokio::sync::oneshot::Receiver<Answer>> {
        #[cfg(test)]
        if !self.sample()
            && let Some(calls) = &mut self.computer_calls
        {
            let (send, receive) = tokio::sync::oneshot::channel();
            self.data.device_approvals.sending(&card);
            calls.call(
                Op::CallosumDeviceApprovalAnswer,
                device_approvals::answer_params(&card, decision, code.as_deref()),
                move |s, reply| {
                    let answer = device_approvals::answer_outcome(&card, decision, reply);
                    s.data.device_approvals.answered(card, answer.clone());
                    let _ = send.send(answer);
                },
            );
            return Some(receive);
        }
        self.live
            .as_ref()?
            .answer_device(&mut self.data, card, decision, code)
    }

    /// A press on one of the choices under message `id`, which the person
    /// sent to `agent` and its chat doesn't hold. The two that send
    /// something pass the input gate first, as the first send did; the
    /// others open the doctor, put the message away or take its words back.
    pub(crate) fn sent_act(
        &mut self,
        pane: u64,
        agent: &str,
        id: &str,
        (does, wake_shown, shown): (Does, bool, &source::reach::ChatAt),
        control: &str,
        tx: &mut Tx,
    ) {
        // The row of a list is named after the message's entry.
        let id = alfonso_chat::list::thing::entry_of(id);
        if let Some(chat) = self.quick_chat_of(tx.window_key(), agent) {
            if does == Does::SendNow {
                source::quick_sessions::chats::sent::send_now(self, pane, &chat, id, control, tx);
            }
            return;
        }
        let Some(sent) = self.data.outbox.get(id) else {
            match does {
                Does::Delete | Does::Discard => self.take_back(agent, id, false, control, tx),
                Does::TryAgain => {
                    self.send_words_again(pane, agent, id, (wake_shown, shown), control, tx);
                }
                _ => {}
            }
            return;
        };
        if matches!(does, Does::TryAgain | Does::SendNow)
            && (self.data.chat_at(agent) != *shown || self.data.waiting_to_write(agent))
        {
            return;
        }
        if sent.sending_after_move()
            || (sent.waits_on_move() && matches!(does, Does::TryAgain | Does::SendNow))
        {
            return;
        }
        match does {
            Does::CallDoctor => {
                crate::chat::pane::call_doctor(self, pane, agent, &sent, tx);
                return;
            }
            // Neither changes anything by itself: the dialog asks first.
            Does::InstallProgram => {
                if let Some(harness) =
                    alfonso_core::panes::harness_install::chat_program(&sent.harness)
                {
                    crate::dialog::harness_program::open(
                        self,
                        harness,
                        alfonso_core::wire::harness_programs::Write::Install,
                        false,
                        &crate::holder::pane_key(pane),
                        tx,
                    );
                }
                return;
            }
            Does::ProgramSettings => {
                crate::dialog::harness_program::open_settings(self, tx);
                return;
            }
            // Each sends once its press has passed the input gate, and
            // shows what it did in the chat then.
            Does::TryAgain => {
                self.retry_sent(pane, agent, sent, (wake_shown, shown), control, tx);
                return;
            }
            Does::SendNow => {
                self.promote_sent(pane, agent, sent, (wake_shown, shown), control, tx);
                return;
            }
            Does::Edit | Does::Delete | Does::Discard => {
                if self.chat_has_refused(agent, id) {
                    self.take_back(agent, id, does == Does::Edit, control, tx);
                    return;
                }
                self.put_away(agent, id, does == Does::Edit, tx);
            }
        }
        // The chat shows what the press did in the frame the press draws.
        self.show_sent();
        self.sync_all_chat_panes();
    }

    /// Sends the actions of this press, after each passes its own gate check.
    pub fn notice_actions(
        &mut self,
        actions: Vec<alfonso_core::wire::user_notices::Action>,
        control: &str,
        tx: &Tx,
    ) {
        if actions.is_empty() || tx.key_repeat() {
            return;
        }
        // A second classification would count one pointer press as a second click.
        let press = self.press_kind(control, tx);
        let operations: Vec<_> = actions
            .iter()
            .map(alfonso_core::panes::notices_panel::operation)
            .collect();
        if !self.allows_list(tx.window_key(), control, &operations, press) {
            return;
        }
        for (action, operation) in actions.into_iter().zip(&operations) {
            if !self.allows_press(tx.window_key(), control, operation, press) {
                continue;
            }
            self.windows
                .get_mut(tx.window_key())
                .notices_panel
                .clear_failure();
            if let Err(reason) = self.send_notice(tx.window_key(), action) {
                let panel = &mut *self.windows.get_mut(tx.window_key()).notices_panel;
                panel.failed(panel.showing(), reason);
            }
        }
    }

    fn send_notice(
        &mut self,
        which: impl Which,
        action: alfonso_core::wire::user_notices::Action,
    ) -> Result<(), String> {
        #[cfg(test)]
        if let Some(calls) = &mut self.notice_calls {
            return calls.send(&action, &mut self.data.notices);
        }
        self.live
            .as_ref()
            .ok_or_else(source::no_notice_link)?
            .send_notice(self.windows.get(which).notices_panel.showing(), action)
    }

    /// Asks for the next older notices, if there is a page left to read.
    pub fn older_notices(&mut self) {
        #[cfg(test)]
        if let Some(calls) = &mut self.notice_calls {
            calls.read(&mut self.data.notices);
            return;
        }
        if let Some(live) = &*self.live {
            live.older_notices(&mut self.data.notices);
        }
    }

    /// How Stop shows in `agent`'s chat now, in the window `which`, whose
    /// hold on it is its own.
    pub fn stop_look(&self, which: impl Which, agent: &str) -> StopLook {
        let Some(key) = self.data.chat_of(agent) else {
            return StopLook::default();
        };
        let run = self.data.chat_stoppable(&key);
        let run = run.as_deref();
        let none = stop::Stop::default();
        let asked = self.data.stops.get(&key).unwrap_or(&none);
        let control = asked.control(run, self.composer(agent).is_some_and(Composer::has_message));
        StopLook {
            control,
            progress: run.and_then(|run| {
                self.windows
                    .get(which)
                    .holds
                    .progress(&stop::hold_key(&key, run))
            }),
            interrupting: run.and_then(|run| {
                self.windows
                    .get(which)
                    .holds
                    .progress(&stop::interrupt_hold_key(&key, run))
            }),
            // The poll lets go of the hint when its time is up
            // (`step_hold`), so this asks only whether it is still kept.
            hint: asked.hint(control.is_some(), opened()),
            failed: asked.failure_words(run),
            run: run.map(str::to_owned),
        }
    }

    /// The pointer went down on Stop in `agent`'s chat, as click `clicks`
    /// of a run of clicks. Starts the hold that stops the Alfonso's running
    /// turn, if the press passes the input gate: stopping a turn acts for
    /// the person, as sending does. Nothing is stopped before the hold has
    /// run its course.
    pub(crate) fn stop_down(
        &mut self,
        agent: &str,
        shown: &source::reach::ChatAt,
        run: Option<&str>,
        clicks: u32,
        tx: &mut Tx,
    ) {
        if self.data.chat_at(agent) != *shown
            || shown
                .key
                .as_ref()
                .and_then(|key| self.data.chat_stoppable(key))
                .as_deref()
                != run
        {
            return;
        }
        self.begin_turn_stop(agent, Press::of_pointer(false, clicks as usize), None, tx);
    }

    pub(crate) fn stop_key_down(&mut self, pane: u64, agent: &str, tx: &mut Tx) {
        // Chat's keyboard rules only ask to start on a fresh Enter press when Stop is offered.
        let press = self.key_press(tx);
        self.begin_turn_stop(
            agent,
            press,
            Some(StopKey {
                pane,
                agent: agent.to_owned(),
            }),
            tx,
        );
    }

    fn begin_turn_stop(&mut self, agent: &str, press: Press, from: Option<StopKey>, tx: &mut Tx) {
        if self.data.out_of_hand(agent) {
            return;
        }
        let Some(key) = self.data.chat_of(agent) else {
            return;
        };
        let Some(run) = self.data.chat_stoppable(&key) else {
            return;
        };
        let may = self
            .data
            .stops
            .get(&key)
            .is_none_or(|stop| stop.may_press(&run, press));
        if !may {
            return;
        }
        let place = self.data.write_place(agent);
        let operation = place.operation(Some(&key), stop::operation(&key.1, &run));
        #[cfg(test)]
        let passed = operation.clone();
        let now = crate::gate::now(self);
        let window = self.windows.get_mut(tx.window_key());
        let started = window.holds.start(
            &stop::hold_key(&key, &run),
            operation,
            press,
            stop::STOP_HOLD,
            &mut window.gate,
            now,
        );
        if let Some(number) = started {
            #[cfg(test)]
            crate::gate::passed(passed);
            let next = tx.clock() + TICK.as_secs_f64();
            *self.windows.get_mut(tx.window_key()).holding = Some(Holding {
                number,
                next,
                action: HeldFor::Turn(
                    TurnTarget {
                        key,
                        run,
                        agent: agent.to_owned(),
                        place,
                    },
                    from,
                ),
            });
            tx.wake_at(next);
        }
    }

    /// The pointer or key came up after a press on Stop in `agent`'s chat. Let go
    /// before the hold ran its course, Stop stops nothing and says how it
    /// is used for a moment. A release can only end a hold, never finish
    /// one.
    pub fn stop_up(&mut self, agent: &str, tx: &mut Tx) {
        if self
            .windows
            .get(tx.window_key())
            .holding
            .as_ref()
            .is_some_and(|hold| matches!(hold.action, HeldFor::Everything { .. }))
        {
            return;
        }
        let held = self
            .data
            .chat_of(agent)
            .zip(self.windows.get(tx.window_key()).holding.as_ref())
            .and_then(|(key, holding)| match &holding.action {
                HeldFor::Turn(held, _) if key == held.key => Some(stop::hold_key(&key, &held.run)),
                _ => None,
            });
        let progress = held.and_then(|key| self.windows.get(tx.window_key()).holds.progress(&key));
        self.windows.get_mut(tx.window_key()).holds.let_go();
        *self.windows.get_mut(tx.window_key()).holding = None;
        let now = crate::gate::now(self);
        if let Some(key) = self.data.chat_of(agent)
            && let Some(until) = self
                .data
                .stops
                .entry(key.clone())
                .or_default()
                .show_release_hint(progress, now)
        {
            // The poll lets the hint go when its time is up, and the chat is
            // drawn again without it.
            let due = tx.clock() + stop::HOLD_HINT.as_secs_f64();
            self.windows
                .get_mut(tx.window_key())
                .hint_due
                .push((due, key, until));
            tx.wake_at(due);
        }
    }

    pub(crate) fn release_chat_stop(&mut self, pane: u64, tx: &mut Tx) -> bool {
        self.release_turn_key(Some(pane), tx)
    }

    pub(crate) fn release_stop_key(&mut self, tx: &mut Tx) -> bool {
        self.release_turn_key(None, tx)
    }

    fn release_turn_key(&mut self, pane: Option<u64>, tx: &mut Tx) -> bool {
        let Some(HeldFor::Turn(_, Some(from))) = self
            .windows
            .get(tx.window_key())
            .holding
            .as_ref()
            .map(|held| &held.action)
        else {
            return false;
        };
        if pane.is_some_and(|pane| pane != from.pane) {
            return false;
        }
        let agent = from.agent.clone();
        self.stop_up(&agent, tx);
        true
    }

    /// Whether the message box of the chat `key` still offers Stop for
    /// `run`, ready to be held: the run can still be stopped, no stop of it
    /// is on its way or answered, and nothing written has put Send back.
    fn stop_offered(&self, key: &Key, run: &str) -> bool {
        let stoppable = self.data.chat_stoppable(key);
        let stoppable = stoppable.as_deref();
        if stoppable != Some(run) {
            return false;
        }
        let drafted = self.chat_composers.iter().any(|(agent, chat)| {
            chat.has_message() && self.data.chat_of(agent).as_ref() == Some(key)
        });
        let none = stop::Stop::default();
        let asked = self.data.stops.get(key).unwrap_or(&none);
        asked.control(stoppable, drafted) == Some(StopControl::Ready)
    }

    /// Hands off an authorized stop after its hold has run its course.
    fn send_turn_stop(&mut self, agent: Option<&str>, key: &Key, run: &str) {
        #[cfg(test)]
        self.chat_stop_operations.push(stop::operation(&key.1, run));
        if let Some(live) = &*self.live {
            live.stop(&mut self.data, agent, key, run);
        } else {
            self.data.stop_unsent(key, run);
        }
    }

    fn send_archive_stop(&mut self, target: crate::dialog::details::archive::StopTarget) {
        let key = target.turn.chat_key();
        let run = &target.turn.run_id;
        #[cfg(test)]
        if let Some(calls) = &mut self.data.agent_dialogs.calls {
            let request = self.data.stops.entry(key.clone()).or_default().begin(run);
            let result = alfonso_core::wire::transcript::recorded_stop(&key, run, &request, calls);
            self.data.stopped(&key, &request, result);
            return;
        }
        self.send_turn_stop(None, &key, run);
    }

    pub(crate) fn begin_archive_stop(
        &mut self,
        target: crate::dialog::details::archive::StopTarget,
        input: crate::dialog::stop_everything::Input,
        press: Press,
        tx: &mut Tx,
    ) {
        let operation = target.turn.stop_operation();
        #[cfg(test)]
        let passed = operation.clone();
        let length = stop::STOP_HOLD;
        let now = crate::gate::now(self);
        let window = self.windows.get_mut(tx.window_key());
        let Some(number) = window.holds.start(
            crate::dialog::details::archive::STOP,
            operation,
            press,
            length,
            &mut window.gate,
            now,
        ) else {
            return;
        };
        #[cfg(test)]
        crate::gate::passed(passed);
        let next = tx.clock() + TICK.as_secs_f64();
        *self.windows.get_mut(tx.window_key()).holding = Some(Holding {
            number,
            next,
            action: HeldFor::ArchiveTurn {
                target,
                input,
                deadline: tx.clock() + length.as_secs_f64(),
                deadline_seen_at: None,
            },
        });
        tx.wake_at(next);
        tx.instant();
    }

    fn holds_archive_stop(&self, which: impl Which) -> bool {
        self.windows
            .get(which)
            .holding
            .as_ref()
            .is_some_and(|hold| matches!(hold.action, HeldFor::ArchiveTurn { .. }))
    }

    /// Starts Stop everything with the same one hold and input gate as Stop.
    pub(crate) fn begin_stop_everything(
        &mut self,
        key: &str,
        operation: alfonso_core::gate::Operation,
        input: crate::dialog::stop_everything::Input,
        press: Press,
        tx: &mut Tx,
    ) {
        self.begin_agent_hold(key, operation, input, press, None, tx);
    }

    pub(crate) fn begin_agent_hold(
        &mut self,
        key: &str,
        operation: alfonso_core::gate::Operation,
        input: crate::dialog::stop_everything::Input,
        press: Press,
        retire: Option<alfonso_core::wire::agent_details::Request>,
        tx: &mut Tx,
    ) {
        let length = alfonso_core::hold::DURATION;
        #[cfg(test)]
        let passed = operation.clone();
        let now = crate::gate::now(self);
        let window = self.windows.get_mut(tx.window_key());
        let Some(number) = window
            .holds
            .start(key, operation, press, length, &mut window.gate, now)
        else {
            return;
        };
        #[cfg(test)]
        crate::gate::passed(passed);
        let next = tx.clock() + TICK.as_secs_f64();
        *self.windows.get_mut(tx.window_key()).holding = Some(Holding {
            number,
            next,
            action: HeldFor::Everything {
                input,
                retire,
                deadline: tx.clock() + length.as_secs_f64(),
                deadline_seen_at: None,
            },
        });
        tx.wake_at(next);
        tx.instant();
    }

    /// Cancels a hold in an Alfonso's dialog in the window `which` when that
    /// window or its dialog changes. A hold is its window's own, so another
    /// window's hold goes on.
    pub(crate) fn cancel_stop_everything(&mut self, which: impl Which) {
        let window = self.windows.get_mut(which);
        if window.holding.as_ref().is_some_and(|held| {
            matches!(
                held.action,
                HeldFor::Everything { .. } | HeldFor::ArchiveTurn { .. }
            )
        }) {
            window.holds.let_go();
            *window.holding = None;
        }
    }

    /// Ends the hold on a control of the workspace in the window `which`,
    /// whatever it was for. False if the hold that is on is the open
    /// doctor's, which times its own and keeps it: nothing under that dialog
    /// takes a press, so a hold this window doesn't time is the doctor's.
    pub(crate) fn end_workspace_hold(&mut self, which: impl Which) -> bool {
        let window = self.windows.get_mut(which);
        if Shown::peek(&window.holds).is_holding() {
            if Shown::peek(&window.holding).is_none()
                && matches!(
                    Shown::peek(&window.dialog),
                    Some(crate::dialog::Dialog::Doctor(_))
                )
            {
                return false;
            }
            window.holds.let_go();
        }
        if Shown::peek(&window.holding).is_some() {
            *window.holding = None;
        }
        true
    }

    /// Lets go only when the input that started this hold, in the window
    /// `which`, was released.
    pub(crate) fn release_stop_everything(
        &mut self,
        which: impl Which,
        released: crate::dialog::stop_everything::Input,
    ) -> bool {
        let matches = self.windows.get(which).holding.as_ref().is_some_and(|held| {
            matches!(held.action,
            HeldFor::Everything { input, .. } | HeldFor::ArchiveTurn { input, .. } if input == released)
        });
        if matches {
            self.cancel_stop_everything(which);
        }
        matches
    }

    /// Moves the hold that is on along the window's clock. When it has run
    /// its course, the stop is sent if what the input gate allowed the press
    /// still stands: a window that moved or left the front meanwhile stops
    /// nothing. Returns whether anything changed to draw.
    fn step_hold(&mut self, tx: &mut Tx) -> bool {
        if self
            .windows
            .get(tx.window_key())
            .reset_focus_return
            .is_some()
            && let Some(restore) = self
                .windows
                .get_mut(tx.window_key())
                .reset_focus_return
                .take()
        {
            restore.apply(tx);
        }
        // A hint's time is up: its chat is drawn again without it.
        let clock = tx.clock();
        let mut changed = self
            .windows
            .get(tx.window_key())
            .hint_due
            .iter()
            .any(|(due, ..)| clock >= *due);
        if changed {
            let mut kept = Vec::new();
            for (due, key, until) in
                std::mem::take(&mut *self.windows.get_mut(tx.window_key()).hint_due)
            {
                if clock >= due {
                    if let Some(stop) = self.data.stops.get_mut(&key) {
                        stop.expire_hint(until);
                    }
                } else {
                    kept.push((due, key, until));
                }
            }
            *self.windows.get_mut(tx.window_key()).hint_due = kept;
            if let Some(next) = self
                .windows
                .get(tx.window_key())
                .hint_due
                .iter()
                .map(|(due, ..)| *due)
                .reduce(f64::min)
            {
                tx.wake_at(next);
            }
        }
        // Looked at before it is taken: taking an empty value is still a
        // write that builds again what reads it.
        if self.windows.get(tx.window_key()).holding.is_none() {
            return changed;
        }
        let Some(mut holding) = self.windows.get_mut(tx.window_key()).holding.take() else {
            return changed;
        };
        if let HeldFor::Command(command) = &mut holding.action {
            if !command.still_held(self, tx) {
                self.windows.get_mut(tx.window_key()).holds.let_go();
                return true;
            }
            if wait_past_deadline(tx, command.deadline, &mut command.deadline_seen_at) {
                *self.windows.get_mut(tx.window_key()).holding = Some(holding);
                return changed;
            }
        }
        if let HeldFor::Physical(hold) = &mut holding.action {
            if !hold.still_held(self, tx) {
                self.windows.get_mut(tx.window_key()).holds.let_go();
                hold.return_focus(tx);
                return true;
            }
            if wait_past_deadline(tx, hold.deadline, &mut hold.deadline_seen_at) {
                *self.windows.get_mut(tx.window_key()).holding = Some(holding);
                return changed;
            }
        }
        if let HeldFor::Interrupt(held) = &holding.action
            && !self.interrupt_still_held(held, tx)
        {
            // The message or the run it would interrupt changed during the
            // hold, or the keyboard left the message box: the hold ends and
            // neither stops nor sends.
            self.windows.get_mut(tx.window_key()).holds.let_go();
            return true;
        }
        if let HeldFor::Turn(target, from) = &holding.action
            && (self.data.write_place(&target.agent) != target.place
                || self.data.chat_of(&target.agent).as_ref() != Some(&target.key)
                || !self.stop_offered(&target.key, &target.run)
                || from.as_ref().is_some_and(|from| {
                    tx.focused() != Some(crate::holder::pane_key(from.pane).as_str())
                        || self
                            .chat_reader(tx.window_key(), from.pane, &from.agent)
                            .and_then(PaneChat::ringed)
                            != Some("now")
                }))
        {
            // Stop left the message box during the hold: the person began
            // to write, or the turn ended. The hold ends with it and stops
            // nothing, whether or not the pointer's release is ever seen.
            self.windows.get_mut(tx.window_key()).holds.let_go();
            return true;
        }
        if let HeldFor::Everything {
            input,
            retire,
            deadline,
            deadline_seen_at,
        } = &mut holding.action
        {
            use crate::dialog::stop_everything::{BUTTON, Input};
            let button = if retire.is_some() {
                crate::dialog::details::HOLD
            } else {
                BUTTON
            };
            if !tx.window_visible() || (*input != Input::Pointer && tx.focused() != Some(button)) {
                self.windows.get_mut(tx.window_key()).holds.let_go();
                return true;
            }
            if wait_past_deadline(tx, *deadline, deadline_seen_at) {
                *self.windows.get_mut(tx.window_key()).holding = Some(holding);
                return changed;
            }
        }
        if let HeldFor::ArchiveTurn {
            target,
            input,
            deadline,
            deadline_seen_at,
        } = &mut holding.action
        {
            use crate::dialog::details::archive;
            use crate::dialog::stop_everything::Input;
            if !tx.window_visible()
                || (*input != Input::Pointer && tx.focused() != Some(archive::STOP))
                || archive::stop_target(self, tx.window_key()).as_ref() != Some(target)
            {
                self.windows.get_mut(tx.window_key()).holds.let_go();
                return true;
            }
            if wait_past_deadline(tx, *deadline, deadline_seen_at) {
                *self.windows.get_mut(tx.window_key()).holding = Some(holding);
                return changed;
            }
        }
        while tx.clock() >= holding.next {
            if let HeldFor::Command(command) = &holding.action
                && tx.clock() < command.deadline
                && holding.next + TICK.as_secs_f64() / 2. >= command.deadline
            {
                holding.next = command.deadline;
                break;
            }
            if let HeldFor::Physical(hold) = &holding.action
                && tx.clock() < hold.deadline
                && holding.next + TICK.as_secs_f64() / 2. >= hold.deadline
            {
                // Rounding when adding ticks must not shorten the hold.
                holding.next = hold.deadline;
                break;
            }
            changed = true;
            match self
                .windows
                .get_mut(tx.window_key())
                .holds
                .tick(holding.number)
            {
                Tick::Running => holding.next += TICK.as_secs_f64(),
                Tick::Finished(done) => {
                    if let HeldFor::Physical(hold) = &holding.action {
                        hold.return_focus(tx);
                    }
                    let now = crate::gate::now(self);
                    if !done.finish(&mut self.windows.get_mut(tx.window_key()).gate, now) {
                        alfonso_core::log_line!(
                            "hold: the window changed during the hold, so nothing was done"
                        );
                    } else {
                        match holding.action {
                            HeldFor::Everything {
                                retire: Some(request),
                                ..
                            } => crate::dialog::details::send_retire(self, request, tx),
                            HeldFor::Everything { .. } => {
                                crate::dialog::stop_everything::send(self, tx.window_key())
                            }
                            HeldFor::Turn(target, _) => {
                                self.send_turn_stop(Some(&target.agent), &target.key, &target.run)
                            }
                            HeldFor::Interrupt(held) => self.finish_interrupt(held, tx),
                            HeldFor::ArchiveTurn { target, .. } => self.send_archive_stop(target),
                            HeldFor::Physical(hold) => match hold.action {
                                reset_hold::Action::Reset(target) => {
                                    self.panes.quotas.clear_confirmation();
                                    source::place_writes::reset(self, target);
                                }
                                reset_hold::Action::DeleteArchive(file) => {
                                    source::archive_fleet::delete(self, file);
                                }
                                reset_hold::Action::Computer { write, .. } => {
                                    source::computer_actions::send(self, write)
                                }
                                reset_hold::Action::LeaveAccount(_) => {
                                    self.panes.computers.account.change_account(true);
                                }
                                reset_hold::Action::DeleteAccount => {
                                    self.panes.computers.account.held(now);
                                }
                                reset_hold::Action::ShellStop(stop) => {
                                    source::shells::stop(self, &stop.agent, &stop.task)
                                }
                                reset_hold::Action::FolderCancel(cancel) => {
                                    crate::panes::projects::send_folder_cancel(
                                        self,
                                        cancel,
                                        tx.window_key(),
                                    )
                                }
                            },
                            HeldFor::Command(command) => {
                                crate::dialog::command_sheet::finish_hold(
                                    self,
                                    tx.window_key(),
                                    &command.operation,
                                );
                            }
                        }
                    }
                    return true;
                }
                // Let go, or another hold started since.
                Tick::Gone => return true,
            }
        }
        tx.wake_at(holding.next);
        *self.windows.get_mut(tx.window_key()).holding = Some(holding);
        changed
    }

    /// Shows, at the end of each chat the window holds, the person's
    /// messages its chat doesn't hold yet, each with how it stands and what
    /// the person can do about it. Returns whether any chat changed.
    fn show_sent(&mut self) -> bool {
        let samples = self.show_sent_in_samples();
        self.draw_chat_lists().0 || samples
    }

    /// The same for the chats of the design's samples, which are no lists.
    fn show_sent_in_samples(&mut self) -> bool {
        let mut any = self.take_refused_words_back();
        let agents: Vec<String> = self.chats.keys().cloned().collect();
        for agent in agents {
            // The outgoing messages belong only to a known Alfonso's chat. Where
            // the chat is one list, they are drawn with it.
            let Some(name) = self.model.agent(&agent).map(|agent| agent.name.as_str()) else {
                continue;
            };
            if self.data.chat_of(&agent).is_some() {
                continue;
            }
            // The model's clock, which moves once a minute: a sent message's
            // line names a day only when a time is on another day, so the
            // minute is exact enough and the line is not made again each frame.
            let now = self.model.now;
            let place = self.data.write_place(&agent);
            let waiting = self.data.waiting_to_write(&agent);
            let sent: Vec<Item> = self
                .data
                .outbox
                .for_agent(&agent)
                .map(|sent| {
                    // Send again on a refused placement goes only to the chat
                    // the message went to, while it is still where it goes.
                    let moved = sent.placement_refusal().is_some()
                        && !self.data.placement_destination(sent);
                    let item = chat::live::outgoing(
                        sent,
                        (None, None),
                        name,
                        outbox::Computers {
                            moved_to: chat::files::target(&self.data, &agent).elsewhere.as_deref(),
                            serving: self
                                .data
                                .serving_name(&agent, sent.computer.as_deref())
                                .as_deref(),
                        },
                        waiting
                            || moved
                            || self.data.out_of_reach(sent)
                            || (place.fingerprint() != sent.computer.as_deref()
                                && !matches!(
                                    sent.state,
                                    outbox::SendState::NotSent(_) | outbox::SendState::Moving
                                )),
                        now,
                        &self.clock,
                    );
                    let item = self.data.with_changed_runner(sent, item);
                    chat::needs_program::shown(
                        sent,
                        &self.data.harness_programs,
                        self.data
                            .serving_name(&agent, sent.computer.as_deref())
                            .as_deref(),
                        item,
                    )
                })
                .collect();
            ShownBy::apply_key(&mut self.chats, &agent, |store| {
                let changed = store
                    .get_mut(&agent)
                    .is_some_and(|chat| chat.set_sent(sent));
                any |= changed;
                changed
            });
        }
        any
    }

    /// Puts words refused with too many files back into the message box.
    fn take_refused_words_back(&mut self) -> bool {
        // Looked at through shared borrows first: taking a chat mutably builds
        // again every pane that shows it, changed or not.
        let refused = |sent: &&outbox::Sent| {
            matches!(
                sent.state,
                alfonso_core::wire::outbox::SendState::TooManyFiles(_)
            )
        };
        let mut agents: Vec<String> = Vec::new();
        for sent in self.data.outbox.sent.iter().filter(refused) {
            if !agents.contains(&sent.agent) {
                agents.push(sent.agent.clone());
            }
        }
        let mut any = false;
        for agent in agents {
            // A reply to a closed question can reach the outbox before
            // the first visit to this chat. Leave it there with its files
            // until there is a message box to receive it.
            let chat = ShownBy::quiet(&mut self.chat_composers).get_mut(&agent);
            let mut restored = Vec::new();
            if let Some(chat) = chat {
                let mut draft = chat.draft.draft().clone();
                for sent in self.data.outbox.for_agent(&agent) {
                    if let Some(words) = chat.files_mut().restore_refused(&draft.text, sent) {
                        draft.text = words;
                        restored.push(sent.id.clone());
                    }
                }
                if !restored.is_empty() {
                    chat.draft.set(draft);
                    self.drafts.set(&agent, chat.draft.draft().clone());
                }
            }
            if !restored.is_empty() {
                any = true;
                self.data.outbox.drop_ids(&restored);
                ShownBy::apply_key(&mut self.chat_composers, &agent, |_| true);
                chat_drafts::follow_in(
                    &mut self.windows,
                    &self.chat_composers,
                    &self.model,
                    &agent,
                );
            }
        }
        if any {
            // Save the handoff as one change, not a restored draft beside
            // the same message waiting to be restored after a restart.
            self.keep_chat_sent();
        }
        any
    }

    /// A press on the line of a stretch in the chat at `chat_key`, in the
    /// window `which`.
    pub fn chat_toggle_stretch(
        &mut self,
        which: impl Which,
        pane: u64,
        chat_key: &str,
        stretch: &str,
    ) {
        self.edit_chat_reader(which, pane, chat_key, |chat, parts| {
            chat.toggle_stretch(stretch, parts)
        });
    }

    /// A press on a piece of thinking in the chat at `chat_key`, in the
    /// window `which`.
    pub fn chat_toggle_thinking(
        &mut self,
        which: impl Which,
        pane: u64,
        chat_key: &str,
        piece: &str,
    ) {
        self.edit_chat_reader(which, pane, chat_key, |chat, parts| {
            chat.toggle_thinking(piece, parts)
        });
    }

    /// `AppSpec::setup`: called once with the waker that redraws the window
    /// from another thread.
    pub fn setup(&mut self, waker: Waker) {
        for window in self.windows.iter_mut() {
            window.native_pages.set_waker(waker.clone());
        }
        self.chat_files.start(waker.clone());
        self.pdf.start(waker.clone());
        // A run with no window takes its picture on the first frame, before
        // a decode thread has answered, so there each creature is waited for.
        let headless = rune::tooling::headless_run().is_some();
        // A direct call to Rune's windowless renderer must also close the gate.
        if headless {
            for window in self.windows.iter_mut() {
                window.gate.look_only();
            }
        }
        // A test's window waits for each creature too. A picture that
        // finishes decoding changes nothing an element holds, only what the
        // shared handle paints, so a kept pane or rail stays right. But in a
        // debug build Rune checks a kept region by printing it and a freshly
        // built copy, one after the other, and the handle prints its decoded
        // size: a decode that lands between the two prints reads as a stale
        // region, and the window tests fail on that warning. Waiting leaves
        // no decode in flight while a test's frames run.
        // The reader's pictures decode there too, and its timing log
        // stamps each one as the cache's waker runs when it finishes.
        let decoded = Shown::peek(&self.panes.reader)
            .pictures
            .clock()
            .waker(waker.clone());
        self.creatures.start(decoded, headless || cfg!(test));
        crate::panes::catalog::sample_logos::make(self);
        // Two file checks say, before the first frame, whether CortexKit is
        // set up here at all, so a computer without it opens on the welcome
        // instead of a notice that it can't reach CortexKit.
        if !self.windows.iter().any(|window| window.gate.looks_only()) {
            self.service.check_hint(&mut self.data, self.run);
        }
        let readiness = source::approval_key::operator_local::Readiness::for_run(
            self.run.looks_only() || self.windows.iter().any(|window| window.gate.looks_only()),
        );
        // Whether the window is live is what it was started as, not what
        // its model says. A scene (a named starting state for pictures,
        // `SCENES` in `main.rs`) may mark the sample's model as live, to
        // draw what a live window shows before anything is read, and that
        // must not make a sample window connect.
        let setup = self.run.is_setup();
        let start = || {
            if setup {
                Live::without_link(waker)
            } else {
                Live::start(waker, readiness)
            }
        };
        if let Some(live) = self.run.read_live(start) {
            *self.data.updates = crate::panes::settings::UpdatesSource::desktop(self.run);
            if !self.windows.iter().any(|window| window.gate.looks_only())
                && let Some(account) = source::desktop_account::Driver::start(self.run, &live)
            {
                self.data
                    .links
                    .account
                    .set_state(source::links::account::Joined::NotYet, Vec::new());
                self.panes.computers.account = account;
            }
            *self.notifications = self.run.desktop(|| {
                let pictures = OPTIONS
                    .get()
                    .and_then(|options| options.notification_cache.clone());
                crate::notifications::Driver::start(&live, pictures)
            });
            *self.live = Some(live);
            source::app_update::connect(self);
        }
        self.creatures.ensure(
            &self.model,
            &self.data.genomes,
            Shown::peek(&self.notifications)
                .as_ref()
                .and_then(|driver| driver.creature_writer.as_ref()),
            self.live.as_ref(),
        );
        self.creatures.colour(&mut self.model, |_| {});
    }

    /// Notes the scale of the screen the window `window` draws on. All windows
    /// share the avatars, so they are drawn for the sharpest screen one of
    /// them is on: made for each window's own, they would be made again at
    /// every frame of two windows on two screens.
    pub(crate) fn saw_creature_scale(&self, window: WindowId, scale: f32) {
        self.windows.get(window).scale.set(scale);
        let scales = self.windows.iter().map(|window| window.scale.get());
        if Shown::peek(&self.creatures).saw_scale(scales.fold(scale, f32::max)) {
            self.wake_for_poll();
        }
    }

    /// `AppSpec::poll` takes queued replies and updates the window. Rune can
    /// call it again after dispatching input in the same frame.
    pub fn poll(&mut self, tx: &mut Tx) -> bool {
        #[cfg(test)]
        if self.test_layout_only {
            return false;
        }
        self.windows.drop_leaving();
        self.settle_covered();
        let taken = self.doctor_check.take(&mut self.data);
        // Another window's edit took this window's page or focused pane.
        if std::mem::take(&mut self.windows.get_mut(tx.window_key()).blur_due) {
            tx.blur();
        }
        let on_screen = tx.window_visible();
        self.windows.get_mut(tx.window_key()).on_screen = on_screen;
        let doctor = taken | crate::dialog::doctor::poll(self, tx);
        let doctor = crate::dialog::doctor::poll_talk(self, tx, taken) || doctor;
        let setup = crate::dialog::setup::poll(self, tx)
            | crate::module_health::poll(self, tx)
            | source::unfinished::poll(self)
            | crate::ui::open_failure::poll(self);
        let minute = self
            .model_clock_tick(tx)
            .or_else(|| crate::panes::analytics::budgets::clock_due(self, tx));
        let (changed, account) = self.poll_window(tx, minute);
        // After it, so a message refused in this poll counts as in sight.
        let programs_due = source::harness_programs::poll(self)
            .into_iter()
            .chain(crate::panes::sign_ins::program_wait_due(self))
            .min();
        self.wake_for(tx.window_key(), programs_due);
        let changed = crate::panes::settings::places::retire_replaced(self)
            | changed
            | self.poll_media_approvals();
        source::profile_reads::poll(self);
        let stored_pictures = crate::stored_pictures::poll(self);
        let restore = crate::dialog::restore::poll(self, tx);
        // A status frame already queued by the archive reader must be applied
        // before a hold can stop the run that frame may have superseded.
        let changed = (self.holds_archive_stop(tx.window_key()) && self.step_hold(tx)) || changed;
        let chat_wakes = self.poll_chat_wakes();
        let interrupts = self.poll_interrupts();
        let chat_moves = self.poll_chat_moves(tx);
        crate::panes::analytics::keep_changed(self, tx.window_key());
        let refused = crate::dialog::call::forget_refused_contents(self, tx.window_key());
        let step_counts = self.poll_step_log_counts();
        let model_names = source::model_name_reads::poll(self);
        let approvals = crate::approvals_panel::close_if_empty(self, tx);
        let presence = source::approval_key::presence_ui::poll(self, tx);
        // After the window's own poll, which decides where each Alfonso is
        // read from. Budgets' editors and dialogs follow the windows that
        // may still hold them.
        let moved_away = crate::dialog::close_if_away(self, tx)
            | crate::panes::analytics::budget_edit::poll(self, tx)
            | crate::panes::analytics::budget_shared::poll(self, tx)
            | crate::panes::analytics::runs_filters::poll(self, tx)
            | crate::dialog::run_detail::poll(self, tx)
            | crate::dialog::run_transcript::poll(self, tx);
        crate::panes::analytics::budget_uncounted::keep_keyboard(self, tx);
        let computer_actions = crate::panes::computers::poll(self, tx)
            | source::one_step::poll(self)
            | source::phone_code::poll(self, tx)
            | crate::dialog::add_phone::poll(self, tx);
        // Before Projects, whose form reads its accounts again once GitHub is
        // connected.
        let github = source::connect_github::poll(self, tx);
        let projects = crate::panes::projects::poll(self, tx);
        let catalog = crate::panes::catalog::poll(self, tx)
            | source::software_updates::poll(self)
            | source::app_update::poll(self, tx)
            // After the link's own changes, which decide what the window
            // says while an update restarts CortexKit.
            | crate::dialog::update::poll(self, tx)
            | source::connections::poll(self)
            | crate::dialog::connection_rules::poll(self, tx);
        // After the Catalog's poll, which counts this computer's connections.
        let (stats, stats_due) = source::stats_reads::poll(self);
        self.wake_for(tx.window_key(), stats_due);
        let backup =
            crate::panes::backup::poll(self, tx) | crate::panes::backup::dialog::poll(self, tx);
        // The answers first, so a page opens its rows by the states it is
        // about to draw.
        let computer_permissions = source::permission_setup::poll(self, tx)
            | crate::panes::settings::computer_permissions::poll(self, tx);
        // After the projects and the vault, whose lists it shows.
        let start = source::start::poll(self, tx);
        let import049 = crate::dialog::import049::poll(self, tx);
        let models_due = crate::dialog::import049::models_due(self);
        self.wake_for(tx.window_key(), models_due);
        let context_place = source::magic_context::poll(self, tx);
        // After Projects has read this computer's directory and the account
        // has handed over its links: the Sessions list binds its computers
        // from both, for every window at once.
        let quick_sessions = source::quick_sessions::poll(self, tx)
            // After everything that can change a form with a Model field.
            | crate::dialog::choose_model::poll(self, tx);
        let desktop = crate::panes::computers::desktop::poll(self, tx);
        let computers = computer_actions | account | desktop;
        let commands = self.poll_commands(tx);
        let notifications = self.poll_notifications(changed, tx);
        let page = crate::panes::document::native_page::poll(self, tx);
        let conversation = crate::dialog::conversation::poll(self, tx);
        let work_lookup = crate::dialog::work::lookup::poll(self, tx);
        // After the window's own poll, which decides where each Fonso is read
        // from and takes what its chat answered.
        source::computer_ids::poll(self, tx);
        let moved_away = source::moved_away::poll(self, tx) || moved_away;
        chat::moved_away::keep_keyboard(self, tx);
        let chat_looks = self.sync_chat_looks(tx.window_key());
        // A voice message's text goes into its box's draft.
        let voice = crate::voice::poll(self, tx);
        // Last, after everything above that can change a shared draft, and
        // before this window draws.
        let boxes = self.sync_boxes(tx.window_key());
        // Check the original operation only after applying replies and edits.
        let screen_reader = source::screen_reader::poll(self, tx);
        let room_posts = crate::panes::room_posts::waiting::poll(self, tx);
        // A New room form's wait for the room hub ending turns its Create on.
        let new_room = crate::dialog::new_room::poll(self, tx);
        // After everything that can change the list of computers.
        let computer_names = self.data.follow_computer_names();
        // A name that came after this poll built the model is in it now, not
        // only with the next arrival or minute: the rail and Fleet read it. A
        // window with no connection keeps the sample it shows.
        if computer_names && Shown::peek(&self.live).is_some() {
            self.rebuild_model(self.model.now, false);
        }
        // Last of all: whether anything is unfinished is only known now.
        let restarted = recovery::restarted::poll(self, tx);
        let shared_now = crate::shared_clock::now(self, tx);
        let looks_only = self.windows.get(tx.window_key()).gate.looks_only();
        if self.drafts.has_work(looks_only, shared_now.seconds()) {
            self.drafts.poll(looks_only, shared_now, tx);
        }
        self.say_goes_again_kept();
        self.save_window_place(if minute.is_some() {
            crate::placement::Save::Minute
        } else {
            crate::placement::Save::View
        });
        self.count_running_calls(tx);
        let any = changed
            || screen_reader
            || stored_pictures
            || restore
            || chat_wakes
            || interrupts
            || chat_moves
            || doctor
            || setup
            || refused
            || step_counts
            || model_names
            || approvals
            || presence
            || moved_away
            || computers
            || github
            || projects
            || quick_sessions
            || catalog
            || stats
            || backup
            || start
            || import049
            || computer_permissions
            || context_place
            || commands
            || notifications
            || page
            || chat_looks
            || boxes
            || room_posts
            || new_room
            || computer_names
            || restarted
            || conversation
            || work_lookup
            || voice;
        #[cfg(any(feature = "tooling", test))]
        crate::poll_log::record(|log| {
            log.app.count(
                any,
                [
                    ("poll_window", changed),
                    ("screen_reader", screen_reader),
                    ("stored_pictures::poll", stored_pictures),
                    ("poll_chat_wakes", chat_wakes),
                    ("poll_interrupts", interrupts),
                    ("doctor_check", doctor),
                    ("setup_and_service", setup),
                    ("drop_refused_chat_views", refused),
                    ("poll_step_log_counts", step_counts),
                    ("source::model_name_reads::poll", model_names),
                    ("approvals_panel::close_if_empty", approvals),
                    ("approval_key::presence_ui::poll", presence),
                    ("dialog::close_if_away", moved_away),
                    ("computers", computers),
                    ("source::connect_github::poll", github),
                    ("panes::catalog::poll", catalog),
                    ("source::stats_reads::poll", stats),
                    ("panes::computers::poll", computer_actions),
                    ("source::desktop_account::poll", account),
                    ("source::quick_sessions::poll", quick_sessions),
                    ("panes::computers::desktop::poll", desktop),
                    ("poll_commands", commands),
                    ("voice::poll", voice),
                    ("poll_notifications", notifications),
                    ("panes::document::native_page::poll", page),
                    ("dialog::conversation::poll", conversation),
                    ("dialog::work::lookup::poll", work_lookup),
                    ("source::start::poll", start),
                    ("dialog::import049::poll", import049),
                    ("computer_permissions", computer_permissions),
                    ("sync_chat_looks", chat_looks),
                    ("sync_boxes", boxes),
                ],
            );
        });
        any
    }

    fn poll_commands(&mut self, tx: &mut Tx) -> bool {
        let mut chats: Vec<_> = self
            .chats_in_sight()
            .into_iter()
            .filter_map(|(subject, key)| match subject {
                Subject::Alfonso(agent) if !self.data.waiting_to_write(&agent) => Some(key),
                _ => None,
            })
            .collect();
        let (_, settled) = crate::dialog::command_sheet::poll(self, tx);
        let mut visible = Vec::new();
        for window in self.windows.ids() {
            let (chat, previews) = self.commands_shown(window);
            chats.extend(chat);
            in_sight::add_new(&mut visible, previews);
        }
        chats.sort_unstable();
        chats.dedup();
        let (changed, due) = source::command_reads::poll(self, &chats, visible);
        self.wake_for(tx.window_key(), due);
        let window = self.windows.id_of(tx.window_key());
        let steps = crate::panes::commands::new_alfonso::sync(self, window);
        crate::panes::commands::sync_window_choices(self, tx.window_key())
            || steps
            || changed
            || settled
    }

    /// The chat whose commands the window `which`'s command dialog lists,
    /// and the previews it shows. Previews are read only for a window that
    /// is active and on screen, as Rune said in that window's own last
    /// poll, or in a run that only looks. Over a quick session the dialog
    /// lists no chat's commands.
    pub(crate) fn commands_shown(
        &self,
        which: WindowId,
    ) -> (
        Option<Key>,
        Vec<alfonso_core::wire::commands::AppPreviewRequest>,
    ) {
        use crate::dialog::Dialog;
        let window = self.windows.get(which);
        let covered = self.covered(which);
        let chat = match &*window.dialog {
            Some(Dialog::CommandSheet(opened)) => Some(opened.chat.clone()),
            Some(Dialog::Commands(_)) if !covered && !self.data.out_of_hand(&window.focus) => {
                self.data.chat_of(&window.focus)
            }
            _ => None,
        };
        if !(*window.window_active && window.on_screen) && !window.gate.looks_only() {
            return (chat, Vec::new());
        }
        let previews = match &*window.dialog {
            Some(Dialog::CommandSheet(opened)) => opened.params.iter().cloned().collect(),
            _ if covered => Vec::new(),
            Some(Dialog::Commands(_)) => window.palette_previews.borrow().clone(),
            None => crate::chat::slash::visible(self, which),
            _ => Vec::new(),
        };
        (chat, previews)
    }

    pub(crate) fn save_window_place(&mut self, event: crate::placement::Save) {
        crate::windows::save(self, event);
    }

    fn poll_window(&mut self, tx: &mut Tx, minute: Option<i64>) -> (bool, bool) {
        // What is read and watched follows what every open window shows,
        // each from its own stored state ([`in_sight`]), whichever window's
        // frame runs this poll.
        let decoded = self.picture_decodes.settle();
        let files_changed = chat::files::poll(self, tx);
        let document = crate::panes::document::poll(self, tx);
        let reader_pdfs = crate::panes::reader::pdf::poll(self, tx);
        crate::panes::reader::poll_open(self, tx.window_key());
        crate::panes::reader::decode_ahead(self);
        // A picture that finished, or failed, since the last poll has what
        // shows it built again.
        crate::pictures::keep_full(self, tx);
        let pictures = crate::panes::reader::keep_pictures(self, tx) | decoded;
        let context_part = crate::dialog::context_part::poll(self, tx);
        // The shared command rows first, so an open call reads what arrived,
        // and again after it, to open the watch a call has just begun to
        // follow.
        let shells = source::shells::poll(self);
        let call = source::call_dialog::poll(self, tx)
            | crate::dialog::call::files::poll(self, tx.window_key());
        let call = call | shells | source::shells::poll(self);
        // The calls of the stretch lines in sight, whose views their words come
        // from.
        let call_lines = self.call_lines_in_sight();
        let step_hold = !self.holds_archive_stop(tx.window_key()) && self.step_hold(tx);
        let flow_confirmation = crate::panes::flow_details::expire(self, tx);
        let shared_now = crate::shared_clock::now(self, tx);
        let quota_confirmation = self.panes.quotas.confirmation_due(shared_now, tx)
            && self.panes.quotas.expire_confirmation(shared_now, tx);
        let held = step_hold | flow_confirmation | quota_confirmation;
        let shown_flows = source::flow_reads::Demand::in_sight(self);
        // A window's Artifacts refinement that its rail filter no longer
        // takes in goes back to every artifact before its lists are read.
        crate::panes::artifacts::settle_filters(self);
        let shown_places = source::artifact_reads::places_in_sight(self);
        crate::panes::settings::refresh_menus(self, tx);
        // What Settings settles here (a model choice taking Routing's
        // answers or new names, or closing once its page is gone) is drawn
        // at once: a write here wakes the window like any arrival.
        let before_settle = crate::shown::write_stamp();
        crate::panes::settings::sync_feature_fold(self);
        let settings_settled = crate::shown::write_stamp() != before_settle;
        let settings = crate::panes::settings::demand(self);
        crate::panes::reader::drafts::settle(self, tx.window_key());
        let reviews_seen = crate::panes::reader::mark_seen(self);
        // A PDF preview's answer wakes this window; the window showing the
        // preview takes it in its own poll.
        let pdf = self.pdf.take_woken();
        // Report these changes whether or not a daemon is connected. A
        // decode wakes only the main window. Rune needs a change here to
        // wake the window that actually shows the picture.
        let window_changed = minute.is_some()
            || files_changed
            || document
            || pictures
            || context_part
            || call
            || held
            || reviews_seen
            || reader_pdfs
            || pdf
            || settings_settled;
        let received = Shown::peek(&self.live)
            .as_ref()
            .map(|_| self.app_clock_ms());
        // The connection's drivers change only their own bookkeeping here
        // (what is followed, watch timestamps, renewal deadlines). A draw reads
        // of `live` only whether it is there and its poll waker, which never
        // change after setup, so this borrow builds no pane again.
        // What paired computers' approvals need from outside the connection.
        let approval_now = self.app_clock_ms();
        // The approval rows open in sight in any window: one that opens reads
        // its computer's status once, and a window that closes or leaves the
        // Computers page no longer counts. A set-up whose owning row, card
        // or dialog went first stops where it stands.
        source::approval_key::owner::sweep(self);
        source::approval_key::settle_unshown(self);
        let approval_rows = source::approval_key::rows_in_sight(self);
        let was_connected = self.data.link.is_connected();
        let gate_now = crate::gate::now(self);
        let changed = if let Some(live) = Shown::quiet(&mut self.live).as_mut() {
            // A hint queued just before the person left Flows must not
            // start a read off screen.
            live.set_flow_demand(&shown_flows);
            live.set_place_demand(&shown_places);
            let _arrivals =
                crate::hang_watch::enter(crate::hang_watch::Part::Arrivals, tx.window_key());
            // Check each arrival before the account poll: a change reversed
            // by another arrival in this batch still invalidates a press.
            let (checks, model) = (&mut self.screen_reader, &*self.model);
            live.take_at(
                &mut self.data,
                &mut self.chat_files,
                received.expect("a live source takes arrivals"),
                &mut |data| checks.arrived(data, model),
            )
        } else {
            false
        };
        let window_changed = crate::module_health::follow(self, tx) || window_changed;
        recovery::reopen::follow_start(self);
        // After the arrivals: an overview just taken may ask for a key whose
        // time to be added ends before anything else wakes this window.
        let window_changed = crate::panes::flow_details::wake_for_keys(self, tx) || window_changed;
        // The account needs the daemon's current check availability. Its
        // current links and device key in turn decide which approval reads
        // can settle or go out in this frame.
        let account = source::desktop_account::poll(self, tx);
        // The Remote Builds answer is judged on both clocks read after the
        // arrivals and account changes above were taken: a reply checked
        // while they were being taken doesn't look checked in the future,
        // and an answer whose deadline passed meanwhile counts as late.
        let (eligibility_wall, eligibility_mono) = (self.app_clock_ms(), Instant::now());
        let eligibility_changed = source::settings_reads::Driver::poll_eligibility(
            Shown::peek(&self.live).as_ref(),
            &mut self.data,
            &settings,
            eligibility_wall,
            eligibility_mono,
        );
        // A Settings control drawn with a Remote Builds answer this window
        // no longer holds lets go of the keyboard before the window's
        // queued keys reach it.
        crate::panes::settings::retire_stale_focus(self, tx);
        let Some(live) = Shown::quiet(&mut self.live).as_mut() else {
            if let Some(at) = minute {
                self.rebuild_model(at, false);
            }
            let creatures = self.poll_creatures();
            // The settings driver's own fields (the watch it holds, whether it
            // follows, when an unshown page lets go) are bookkeeping no draw
            // reads: only handlers read `settings_reads`. What it reads into
            // goes to `data`, whose cells it borrows only to change them.
            let (settings_changed, _) =
                Shown::quiet(&mut self.settings_reads).poll(None, &mut self.data, settings);
            let settings_changed = settings_changed | eligibility_changed;
            #[cfg(test)]
            let detail_pages_changed = self.poll_detail_pages().0;
            #[cfg(not(test))]
            let detail_pages_changed = false;
            // The design sample connects to nothing, and still shows what
            // the person tried to send to it, as not sent.
            source::cache_reads::poll(self);
            let cache_history = source::cache_history::poll(self);
            if cache_history {
                self.rebuild_model(minute.unwrap_or(self.model.now), false);
            }
            source::cache_history::refresh_notices(self);
            let (_, _older, room_changed) = self.poll_rooms(tx);
            #[cfg(test)]
            let room_changed = if let Some(calls) = &mut self.room_older_calls {
                _older.iter().fold(room_changed, |changed, room| {
                    self.data.replay_earlier_room_page(room, |params| {
                        calls
                            .call(Op::CoreRoomRead, params)
                            .map_err(|error| error.to_string())
                            .and_then(|bytes| rooms::decode_detail(&bytes))
                    }) | changed
                })
            } else {
                room_changed
            };
            let sides = crate::dialog::work::sides_in_sight(self);
            for (_, worker) in &sides {
                source::work_reads::poll(None, &mut self.data, worker, Instant::now());
            }
            let chat_lists = self.poll_chat_screens();
            let asked = crate::panes::ask_dialog::poll(self, tx);
            let agent_dialogs = crate::dialog::poll_agent_dialogs(self, tx)
                | crate::chat::arrival::poll_read_failure(self, tx);
            let device = crate::panes::device_approvals::dialog::poll(self);
            #[cfg(test)]
            {
                self.read_permissions_for_test();
                self.read_account_approvals();
                self.read_chat_thumbs_for_test();
                source::artifact_reads::replay_place_reads(self, &shown_places);
                crate::panes::reader::replay_reads(self);
            }
            let sent = self.show_sent_in_samples();
            let waiting: HashSet<String> = self.data.asks.held_ids().map(str::to_owned).collect();
            self.chats_beside.waits_for(&waiting);
            self.poll_chat_screens();
            let (drawn, drawn_due) = self.draw_chat_lists();
            if let Some(wait) = drawn_due {
                tx.wake_at(tx.clock() + wait.as_secs_f64());
            }
            let chats = self.sync_held_chat_panes() || drawn;
            let window = tx.window_key().map(str::to_owned);
            self.glide_arrivals(window.as_deref(), tx);
            let any = window_changed
                || sent
                || creatures
                || chats
                || settings_changed
                || detail_pages_changed
                || cache_history
                || room_changed
                || chat_lists
                || asked
                || agent_dialogs
                || device;
            #[cfg(any(feature = "tooling", test))]
            crate::poll_log::record(|log| {
                log.window.count(
                    any,
                    [
                        ("changed = Live::take", false),
                        ("creatures", creatures),
                        ("minute.is_some()", minute.is_some()),
                        ("files_changed", files_changed),
                        ("document", document),
                        ("context_part", context_part),
                        ("call", call),
                        ("pictures", pictures),
                        ("held", held),
                        ("held: step_hold", step_hold),
                        ("held: Flows confirmation", flow_confirmation),
                        ("held: Quotas confirmation", quota_confirmation),
                        ("settings_changed", settings_changed),
                        ("detail_pages_changed", detail_pages_changed),
                        ("room_changed", room_changed),
                        ("chat_lists", chat_lists),
                        ("older_started", false),
                        ("chat_panes", chats),
                        ("sent", sent),
                        ("asked", asked),
                        ("agent_dialogs", agent_dialogs),
                        ("reviews_seen", reviews_seen),
                        ("device", device),
                    ],
                );
            });
            return (any, account);
        };
        let received = received.expect("a live source takes arrivals");
        // Before any read: an Alfonso whose place or computer's link changed
        // forgets what was read through its old binding.
        let changed = live.rebind(&mut self.data) || changed;
        // A failed read or a lost link this frame brought is looked at in it.
        let changed = source::waited_out::poll(&mut self.data, gate_now, tx) || changed;
        // Each paired computer's own asks are followed over its link.
        live.follow_computers(&mut self.data);
        // A holder lookup and the new holder's link can arrive together.
        live.follow_moved_reviews(&mut self.data);
        live.follow_moved_questions(&mut self.data);
        // And what it holds for this desktop's approvals, with its presence
        // requests. This desktop's account key is taken here, after the
        // account's own poll and every arrival, so the reads are bound to the
        // key the account holds now.
        let device_key = self.panes.computers.account.account_key();
        let now = approval_now;
        live.run_approval_keys(&mut self.data, device_key, approval_rows, now);
        live.read_run_charts(&mut self.data, tx);
        if changed
            && self
                .chat_files
                .thumbs_changed(&self.data.chat_thumbs, &self.creatures)
        {
            self.chat_files
                .take_thumbs(&self.data.chat_thumbs, &self.creatures);
        }
        // Quiet, for the reason given where the poll first polls the
        // settings driver without a connection.
        let (settings_changed, settings_due) =
            Shown::quiet(&mut self.settings_reads).poll(Some(live), &mut self.data, settings);
        let settings_changed = settings_changed | eligibility_changed;
        let changed = source::cache_history::poll(self) || changed;
        if !self.data.room_creations.is_empty() {
            for reply in std::mem::take(&mut *self.data.room_creations) {
                crate::dialog::new_room::finished(self, &reply.id, &reply.title, reply.result);
            }
        }
        if !self.data.notice_failures.is_empty() {
            for (showing, reason) in self.data.notice_failures.drain(..) {
                self.windows
                    .get_mut(tx.window_key())
                    .notices_panel
                    .failed(showing, reason);
            }
        }
        if changed {
            let sampled = minute.unwrap_or(received);
            if *self.arrival_clock != sampled {
                *self.arrival_clock = sampled;
            }
            let at = minute.unwrap_or_else(|| {
                // The shared clock is stable between ticks, including on
                // arrivals. Catch up if the first frame after a pause takes
                // an arrival before it takes the minute's wake, and for an
                // approval filed since the last tick: by the older time it
                // would lie in the future, and couldn't be allowed until the
                // next tick.
                if self.model.source != Source::Live
                    || (!was_connected && self.data.link.is_connected())
                    || self.data.approvals.filed_between(self.model.now, sampled)
                    || sampled.saturating_sub(self.model.now)
                        > alfonso_core::live::CLOCK_REFRESH.as_millis() as i64
                {
                    sampled
                } else {
                    self.model.now
                }
            });
            self.rebuild_model(at, true);
            self.follow_fleet();
            self.keep_focus();
            self.fill_groups();
            let asked = self
                .windows
                .get(tx.window_key())
                .alone
                .as_ref()
                .and_then(|name| {
                    let agent = self.model.agents.iter().find(|agent| agent.name == *name)?;
                    Some(agent.id.clone())
                });
            if let Some(agent) = asked {
                *self.windows.get_mut(tx.window_key()).alone = None;
                let pane = OPTIONS.get().and_then(|options| options.pane);
                let window = self.windows.id_of(tx.window_key());
                self.show_pane_alone_in(window, agent, pane.unwrap_or(views::Component::Chat));
            }
        } else if let Some(at) = minute {
            if *self.arrival_clock != at {
                *self.arrival_clock = at;
            }
            self.rebuild_model(at, false);
        }
        let creatures = self.poll_creatures();
        if changed || minute.is_some() {
            crate::shell::refresh_rail_menu(self);
        }
        // What came back from a send about an ask lands in the frame that
        // took it: the window may draw no other for a while.
        let asked = crate::panes::ask_dialog::poll(self, tx);
        // A permission answer or its follow-up read can change a listed
        // card after this frame built the pending list. No watch event is
        // guaranteed to follow, so update the list and close any obsolete
        // review now. Idle frames need neither pass.
        let listed = Shown::version(&self.data.approvals);
        let asked = source::approval_key::card_demand::poll(self, now) | asked;
        // After the reviews' own step, which settles a list that was read
        // again and prepares the Allow a first press goes on with.
        let asked = source::approval_key::first_allow::poll(self, tx) | asked;
        let asked = if Shown::version(&self.data.approvals) == listed {
            asked
        } else {
            self.rebuild_model(self.model.now, false);
            crate::panes::ask_dialog::follow_replaced(self, tx);
            true
        };
        // After the arrivals above, which can say that something was answered,
        // and before the question that shows what became of a deletion.
        let answers = source::answer_history::poll(self);
        let agent_dialogs = crate::dialog::poll_agent_dialogs(self, tx)
            | crate::chat::arrival::poll_read_failure(self, tx)
            | answers;
        let device = crate::panes::device_approvals::dialog::poll(self);
        let (detail_pages_changed, detail_pages_due) = self.poll_detail_pages();
        source::cache_reads::poll(self);
        source::cache_history::refresh_notices(self);
        // The chats in sight are followed and the others let go, on every
        // frame: which ones are in sight changes with the view, with the
        // Alfonso a group shows, and with what Prefrontal says of sessions.
        let shown = self.chats_in_sight();
        let released = self.drop_unshown_chats();
        let artifacts = self.artifacts_in_sight();
        let artifacts_there = self.artifacts_on_pages();
        // Again after the model was rebuilt: each place list follows its
        // window's rail filter, which the new model may have moved a
        // refined project or Alfonso out of.
        crate::panes::artifacts::settle_filters(self);
        let places = source::artifact_reads::places_in_sight(self);
        let readers = crate::panes::reader::wanted(self);
        let ahead = crate::panes::reader::ahead(self);
        let flows = source::flow_reads::Demand::in_sight(self);
        let runs_tab = source::runs_tab::sights(self);
        let spending = crate::panes::analytics::budgets::in_sight(self);
        let wall = self.app_clock_ms();
        let computers = source::computer_reads::Demand::in_sight(self);
        let analytics = source::analytics_reads::Demand::in_sight(self);
        let homes = self.home_chats_in_sight();
        // A view or focus change can bring an Alfonso into sight without a
        // new fleet row, so also check pane reads when the model didn't change.
        let shown_agents = self.agents_in_sight();
        // A workspace's page names its heads with their personas, which only
        // their details say.
        let named_agents: HashSet<String> = self
            .on_pages_in_sight(|window| crate::panes::projects::heads_in_sight(self, window))
            .into_iter()
            .collect();
        let context_agents = self.context_agents_in_sight();
        let plan_agents = crate::dialog::plan_change::agents_open(self);
        let page_agents = self.agents_on_pages();
        let covered_chats = self.covered_map_chats();
        self.settle_covered();
        // The asks that wait on the person now, as each computer's
        // Prefrontal lists them. An ask card says that it waits from these
        // lists, and not from the chat.
        let waiting: HashSet<String> = self.data.asks.held_ids().map(str::to_owned).collect();
        self.chats_beside.waits_for(&waiting);
        let permissions_shown = source::permission_reads::in_sight(self);
        source::permission_reads::elsewhere::follow_pages(self);
        let (showing, older, room_changed) = self.poll_rooms(tx);
        let (thumbs, thumbs_due) = chat::files::thumbs_due(self, Instant::now());
        let call_thumbs = crate::dialog::call::thumbs_in_sight(self);
        let mut room_due = None;
        let mut older_started = false;
        let mut spending_due = None;
        let mut runs_changed = false;
        let mut runs_due = None;
        let mut reader_reads = None;
        // A quiet borrow, for the reason given above where the connection is
        // first taken in this poll.
        source::magic_context::demand(self);
        let chat_lists = self.poll_chat_screens();
        let shared_now = crate::shared_clock::now(self, tx);
        if let Some(live) = Shown::quiet(&mut self.live).as_mut() {
            live.watch_room_list(&mut self.data);
            for room in showing {
                let watch_due = live.watch_room(&mut self.data, &room);
                let read_due = live.read_room(&mut self.data, &room);
                room_due = room_due.into_iter().chain(watch_due).chain(read_due).min();
            }
            for room in older {
                older_started |= live.read_room_earlier(&mut self.data, &room);
            }
            live.read_permissions(&mut self.data, permissions_shown);
            live.read_agents(
                &mut self.data,
                &shown_agents.iter().cloned().collect(),
                &named_agents,
            );
            live.read_context(&mut self.data, &context_agents);
            let plans = page_agents.iter().chain(&plan_agents);
            live.follow_paired_plans(&mut self.data, plans.map(String::as_str));
            live.read_artifacts(&mut self.data, &artifacts);
            let more = Shown::quiet(&mut self.panes.artifacts).take_more();
            live.read_place_artifacts(&mut self.data, &places, &more, shared_now, tx);
            // Every artifact list in sight also lists what each paired
            // computer lists.
            live.read_artifacts_there(
                &mut self.data,
                &artifacts_there.union(&places).cloned().collect(),
                &more,
            );
            // Each request for more is taken only when there is one: taking
            // from a pane's state is a write, and builds that pane again.
            let more_files = if self.panes.reader.wants_more_files() {
                self.panes.reader.take_more_files()
            } else {
                None
            };
            reader_reads = live.read_reader(&mut self.data, &readers, more_files.as_deref());
            live.read_ahead(&mut self.data, &ahead);
            live.read_flows_there(&mut self.data, &flows, wall, shared_now, tx);
            live.read_flows(&mut self.data, flows, shared_now, tx);
            (runs_changed, runs_due) = live.read_runs_tab(&mut self.data, runs_tab, Instant::now());
            spending_due = live.read_spending(&mut self.data, spending, wall);
            live.read_computers(&mut self.data, computers, shared_now, tx);
            live.read_analytics(&mut self.data, analytics, tx);
            live.read_call_views(&mut self.data, &call_lines);
            live.read_chat_thumbs(&mut self.data, thumbs);
            live.read_call_thumbs(&mut self.data, call_thumbs);
            live.read_chat_attachment_limits(
                &mut self.data,
                shown.iter().filter_map(|(subject, key)| match subject {
                    Subject::Alfonso(agent) => Some((agent.as_str(), key)),
                    _ => None,
                }),
            );
            live.read_map_states(
                &mut self.data,
                homes.iter().filter_map(|(_, component, key)| {
                    (*component == views::Component::ContextMap).then_some(key)
                }),
                shown
                    .iter()
                    .filter_map(|(subject, key)| (!subject.read_only()).then_some(key)),
                &covered_chats,
            );
            live.read_list_marks(&mut self.data, self.chats_beside.messages());
            live.read_listed_asks(&mut self.data, self.chats_beside.asks());
        }
        let permissions_there = crate::panes::permissions::elsewhere::poll(self, tx);
        // Again now this poll has taken what was read: a file read ahead
        // that just came starts decoding at once.
        crate::panes::reader::decode_ahead(self);
        if let Some(started) = reader_reads {
            crate::panes::reader::reads_sent(self, &started);
        }
        self.read_account_approvals();
        self.read_closed_asks();
        crate::dialog::step::read_cut_off(self);
        let sent = self.show_sent_in_samples();
        let (drawn, drawn_due) = self.draw_chat_lists();
        self.poll_presence();
        let sides = crate::dialog::work::sides_in_sight(self);
        let side_due = sides
            .iter()
            .filter_map(|(_, worker)| {
                source::work_reads::poll(self.live.as_ref(), &mut self.data, worker, Instant::now())
            })
            .min();
        // A folder job's next owed read or watch, or the end of a wait the
        // vault asked for, wakes the window once.
        let folders_due = crate::panes::projects::folders_due(self);
        // A run's age uses the shared model clock, not the reply-pacing wake.
        self.wake_for(
            tx.window_key(),
            drawn_due
                .into_iter()
                .chain(room_due)
                .chain(folders_due)
                .chain(spending_due)
                .chain(runs_due)
                .chain(side_due)
                .chain(settings_due)
                .chain(detail_pages_due)
                .chain(thumbs_due)
                .min(),
        );
        let chat_panes = self.sync_held_chat_panes() || drawn;
        let window = tx.window_key().map(str::to_owned);
        self.glide_arrivals(window.as_deref(), tx);
        let any = window_changed
            || changed
            || runs_changed
            || creatures
            || settings_changed
            || detail_pages_changed
            || chat_panes
            || sent
            || room_changed
            || chat_lists
            || older_started
            || released
            || asked
            || agent_dialogs
            || permissions_there
            || device;
        #[cfg(any(feature = "tooling", test))]
        crate::poll_log::record(|log| {
            log.window.count(
                any,
                [
                    ("changed = Live::take", changed),
                    ("runs_changed", runs_changed),
                    ("creatures", creatures),
                    ("minute.is_some()", minute.is_some()),
                    ("files_changed", files_changed),
                    ("document", document),
                    ("context_part", context_part),
                    ("call", call),
                    ("pictures", pictures),
                    ("held", held),
                    ("held: step_hold", step_hold),
                    ("held: Flows confirmation", flow_confirmation),
                    ("held: Quotas confirmation", quota_confirmation),
                    ("settings_changed", settings_changed),
                    ("detail_pages_changed", detail_pages_changed),
                    ("room_changed", room_changed),
                    ("chat_lists", chat_lists),
                    ("older_started", older_started),
                    ("released", released),
                    ("chat_panes", chat_panes),
                    ("sent", sent),
                    ("asked", asked),
                    ("agent_dialogs", agent_dialogs),
                    ("permissions_there", permissions_there),
                    ("reviews_seen", reviews_seen),
                    ("device", device),
                ],
            );
        });
        (any, account)
    }

    fn poll_detail_pages(&mut self) -> (bool, Option<Duration>) {
        let near = self.on_pages_in_sight(|window| crate::panes::detail_end::near(self, window));
        let (changed, due) =
            source::agent_reads::poll_pages(self.live.as_ref(), &mut self.data, near);
        let let_go = crate::panes::detail_end::let_go_unshown(self)
            | crate::notices_panel::let_go_unshown(self);
        (changed || let_go, due)
    }

    fn poll_creatures(&mut self) -> bool {
        let scale_changed = Shown::peek(&self.creatures).scale_changed();
        if !scale_changed && self.data.rendered_avatars.is_empty() {
            return false;
        }
        let finished = std::mem::take(&mut self.data.rendered_avatars);
        let writer = Shown::peek(&self.notifications)
            .as_ref()
            .and_then(|driver| driver.creature_writer.as_ref());
        let mut changed = false;
        Shown::apply(&mut self.creatures, |creatures| {
            for result in finished {
                changed |= creatures.take(result, &self.model, writer);
            }
            if scale_changed {
                changed |=
                    creatures.ensure(&self.model, &self.data.genomes, writer, self.live.as_ref());
            }
            changed
        });
        if changed {
            ShownBy::apply(&mut self.model, |model| {
                let mut keys = Vec::new();
                self.creatures
                    .colour(model, |id| keys.push(Some(id.to_owned())));
                Change::Keys(keys)
            });
        }
        changed
    }

    /// Builds the model again with `at` as its clock. Every pane words its
    /// ages and countdowns from that clock. A live creature can become
    /// sleepy on a minute tick even without a new fleet row.
    ///
    /// Does nothing while the model is still the one what it's made from
    /// gives: the words of a reply arrive many times a second, and none of
    /// them is in the model.
    fn rebuild_model(&mut self, at: i64, source_changed: bool) {
        self.data.follow_computer_names();
        let held = ShownBy::peek(&self.model);
        let Some(mut model) = self.built_model.again(&self.data, at, held) else {
            return;
        };
        if source_changed || model.source == Source::Live {
            let writer = Shown::peek(&self.notifications)
                .as_ref()
                .and_then(|driver| driver.creature_writer.as_ref());
            Shown::apply(&mut self.creatures, |creatures| {
                creatures.ensure(&model, &self.data.genomes, writer, self.live.as_ref())
            });
        }
        self.creatures.colour(&mut model, |_| {});
        ShownBy::apply(&mut self.model, |held| {
            let (mut agents, fleet) = model.changes_from(held);
            if !fleet && !agents.is_empty() && !model.places_as(held) {
                agents.insert(subjects::PLACES.to_owned());
            }
            if !fleet {
                let faces = subjects::changed_faces(&agents, &model, held);
                agents.extend(faces);
            }
            *held = model;
            if fleet {
                Change::All
            } else {
                Change::Keys(agents.into_iter().map(Some).collect())
            }
        });
    }

    /// Keeps one wake a minute ahead while the window shows live data, and
    /// answers the present time when that minute has passed, so the model's
    /// clock moves on a computer where nothing else arrives. It is the one
    /// thing that redraws a window at rest, and it starts no read. The
    /// design sample and recorded scenes get no wake: their clock stays
    /// fixed, so a picture of them doesn't depend on when it was taken.
    fn model_clock_tick(&mut self, tx: &mut Tx) -> Option<i64> {
        let running = self.live.is_some();
        #[cfg(test)]
        let running = running || self.test_clock.is_some();
        if !running || self.model.source != Source::Live {
            if self.windows.get(tx.window_key()).model_clock_at.is_some() {
                *self.windows.get_mut(tx.window_key()).model_clock_at = None;
            }
            return None;
        }
        let clock = tx.clock();
        let due = self
            .windows
            .get(tx.window_key())
            .model_clock_at
            .is_some_and(|at| clock >= at);
        if self.windows.get(tx.window_key()).model_clock_at.is_none() || due {
            let next = clock + alfonso_core::live::CLOCK_REFRESH.as_secs_f64();
            *self.windows.get_mut(tx.window_key()).model_clock_at = Some(next);
            tx.wake_at(next);
        }
        if !due {
            return None;
        }
        Some(self.app_clock_ms())
    }

    pub(crate) fn app_clock_ms(&self) -> i64 {
        let now = self.app_clock_reader();
        now()
    }

    /// Keep a reader, not the time of the press, while the app lends its
    /// mutable state to a write. Each check gets the time it actually runs.
    pub(crate) fn app_clock_reader(&self) -> impl Fn() -> i64 + use<> {
        let clock = self.clock.clone();
        #[cfg(test)]
        let test_clock = self.test_clock.clone();
        move || {
            #[cfg(test)]
            if let Some(clock) = &test_clock {
                return clock.get();
            }
            clock.now()
        }
    }

    /// Reads the whole of the closed ask open in each window's dialog,
    /// once, while that dialog is open.
    fn read_closed_asks(&mut self) {
        for window in self.windows.ids() {
            let Some((id, agent)) = crate::panes::ask_dialog::read_due(self, window) else {
                continue;
            };
            let asked = self
                .live
                .as_ref()
                .is_some_and(|live| live.read_closed_ask(&mut self.data, &id, &agent));
            crate::panes::ask_dialog::read_asked(self, window, asked);
        }
    }

    fn read_account_approvals(&mut self) {
        let shown = self
            .windows
            .ids()
            .into_iter()
            .any(|window| source::account_reads::visible(self, window));
        #[cfg(test)]
        if (shown
            || (!self.sample()
                && self
                    .windows
                    .ids()
                    .into_iter()
                    .any(|window| source::account_reads::pane_visible(self, window))))
            && let Some(calls) = &mut self.computer_calls
        {
            if self
                .data
                .device_approvals
                .due_after(source::account_reads::FALLBACK)
            {
                self.data.device_approvals.begin_read();
                calls.call(
                    Op::CallosumDeviceApprovalsRead,
                    device_approvals::read_params(),
                    |s, reply| {
                        s.data
                            .device_approvals
                            .landed(device_approvals::read_outcome(reply));
                    },
                );
            }
            return;
        }
        if let Some(live) = &*self.live {
            live.read_account(&mut self.data, shown);
        }
    }

    /// The thumbnail reads a connected window's poll makes, sent to a test's
    /// stand-in connection instead.
    #[cfg(test)]
    fn read_chat_thumbs_for_test(&mut self) {
        use alfonso_core::wire::media;
        if self.computer_calls.is_none() {
            return;
        }
        let (mut due, _) = chat::files::thumbs_due(self, Instant::now());
        due.extend(
            crate::dialog::call::thumbs_in_sight(self)
                .into_iter()
                .map(|(key, digest)| (key, media::Name::Digest(digest))),
        );
        let Some(calls) = &mut self.computer_calls else {
            return;
        };
        for (key, name) in due {
            let digest = name.held_as().to_owned();
            if !self.data.chat_thumbs.due(&digest, Instant::now()) {
                continue;
            }
            self.data.chat_thumbs.reading(&digest);
            calls.call(
                Op::OccipitalMedia,
                name.thumb_params(&key),
                move |s, reply| {
                    let result = media::thumb_reply(&name, reply);
                    s.data.chat_thumbs.landed(&digest, result, Instant::now());
                    if s.chat_files
                        .thumbs_changed(&s.data.chat_thumbs, &s.creatures)
                    {
                        s.chat_files.take_thumbs(&s.data.chat_thumbs, &s.creatures);
                    }
                },
            );
        }
    }

    /// Has the window drawn again after `due`, when a reply's next words
    /// are due then: a window at rest draws no frame by itself.
    fn wake_for(&mut self, which: impl Which, due: Option<Duration>) {
        let now = Instant::now();
        if self.windows.get(which).wake_at.is_some_and(|at| at <= now) {
            *self.windows.get_mut(which).wake_at = None;
        }
        let (Some(wait), Some(live)) = (due, &*self.live) else {
            return;
        };
        // One wake at a time. Each wake draws a frame and each frame comes
        // back here, so a wake set on every frame would breed: every frame
        // drawn for another reason would add one more that never ends.
        let at = now + wait;
        if self
            .windows
            .get(which)
            .wake_at
            .is_none_or(|set| at + SOONER < set)
        {
            live.wake_in(wait);
            *self.windows.get_mut(which).wake_at = Some(at);
        }
    }

    /// Shows the chats that a recording gave as those of recordings, which take no
    /// message, for the first window.
    pub(crate) fn project_recorded_chat(&mut self) {
        let first = self.windows.first_id();
        let listed = self.chat_panes_in_sight(first).into_iter();
        let listed: Vec<Key> = listed
            .filter_map(|(_, agent, _)| self.data.chat_of(agent))
            .collect();
        for chat in listed {
            Shown::apply(&mut self.chats_beside.recorded, |held| held.insert(chat));
        }
        self.sync_chat_panes(first);
    }

    /// Gives every group that has no Alfonso yet one to show: the Alfonso
    /// in focus, then the rail's, in its order, each taken by one group of a
    /// view. A group with none to take stays as it is until the fleet
    /// brings one. The pages are shared, so the groups they fill follow one
    /// window, the first, whichever window's frame runs this: its focus and
    /// rail list give the candidates, and a group it picked an Alfonso for
    /// is left as it is.
    fn fill_groups(&mut self) {
        let candidates = self.group_candidates();
        let first = &Shown::peek(&self.windows.first_window().pages).choices;
        let fleet = Shown::peek(&self.data.fleet);
        let mut filled = false;
        Shown::apply(&mut self.pages, |pages| {
            filled = pages.fill_groups(first, &candidates, fleet);
            filled
        });
        if filled {
            self.refresh_views();
        }
    }

    pub(crate) fn group_candidates(&self) -> Vec<String> {
        let first = self.windows.first_window();
        alfonso_core::views::group_candidates(&self.model, &first.focus, &first.rail_list)
    }

    /// Records that pane `pane` took or lost the keyboard in the window `key`.
    pub fn pane_focus(&mut self, key: impl Which, pane: u64, on: bool) {
        let window = self.windows.get(key);
        if !on {
            if *window.focused_pane == Some(pane) {
                let window = self.windows.get_mut(key);
                *window.focused_pane = None;
                window.left_pane = Some(pane);
            }
            return;
        }
        let view = window.view.id.clone();
        let group = window
            .view
            .root
            .pane_subject(pane)
            .map(|(group, agent)| (group, agent.to_owned()));
        let window = self.windows.get_mut(key);
        *window.focused_pane = Some(pane);
        if let Some((group, agent)) = group {
            if window.pages.last_group.get(&view) != Some(&group) {
                window.pages.last_group.insert(view, group);
            }
            if !agent.is_empty() && *window.focus != agent {
                window.work_search.leave();
                *window.focus = agent;
            }
        }
    }

    /// Keeps the window `which`'s `pointer_led` as Rune's focus rings have
    /// it there: true after a press, false after a key that navigates or
    /// focus a key brought. Written only when it changes, since every pane
    /// with a picked row reads it. A window that has closed keeps nothing.
    pub fn pointer_leads(&mut self, which: impl Which, led: bool) {
        if let Some(window) = self.windows.live_mut(which)
            && *window.pointer_led != led
        {
            *window.pointer_led = led;
        }
        if !led {
            self.clicked(which, false);
        }
    }

    /// Keeps whether the person clicked in the window `which` after the
    /// last key that navigates.
    pub(crate) fn clicked(&mut self, which: impl Which, clicked: bool) {
        if let Some(window) = self.windows.live_mut(which)
            && *window.clicked != clicked
        {
            *window.clicked = clicked;
        }
    }

    /// Keeps each window's focus on its Alfonso while the model has it, and
    /// otherwise moves it to the Alfonso first on the rail.
    pub fn keep_focus(&mut self) {
        let first = self.model.by_need().first().map(|agent| agent.id.clone());
        for window in self.windows.iter_mut() {
            if self.model.agent(&window.focus).is_some() {
                continue;
            }
            if let Some(agent) = &first {
                *window.focus = agent.clone();
            }
        }
    }

    pub fn agent(&self, id: &str) -> Option<&Agent> {
        self.agent_model(id).agent()
    }

    /// Whether the window draws the sample fleet.
    pub fn sample(&self) -> bool {
        self.fleet_model().source == Source::Sample
    }
}

impl Default for App {
    fn default() -> Self {
        App::new()
    }
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen_tests::window;
    use crate::views::Component;

    fn minute_window() -> (rune::Runtime<App>, std::rc::Rc<std::cell::Cell<i64>>) {
        use crate::screen_tests::{settle, window_of};
        use crate::views::{Axis, Child, Extent, Node};

        let mut rt = window_of((1500., 1050.));
        let clock = std::rc::Rc::new(std::cell::Cell::new(0));
        rt.update(|s, _| {
            crate::live_device_approval_readings(s);
            crate::live_quota_readings(s);
            clock.set(s.model.now);
            s.test_clock = Some(clock.clone());
            let held = &mut s.data.device_approvals;
            let mut cards = held.pending();
            cards[1].due_at = Some(clock.get() + 30_000);
            held.begin_read();
            held.landed(Ok((cards, Vec::new())));
            s.computer_calls = Some(Default::default());
            crate::pane_alone(s, Component::Quotas);
            s.edit_shown(|page| {
                page.edit_root(|root| {
                    *root = Node::Split {
                        axis: Axis::Row,
                        children: vec![
                            Child {
                                node: root.clone(),
                                size: Extent::Fr(2.),
                            },
                            Child {
                                node: Node::Pane {
                                    id: 3,
                                    component: Component::DeviceApprovals,
                                    tabs: Vec::new(),
                                    chat_detail: None,
                                },
                                size: Extent::Fr(1.),
                            },
                        ],
                    }
                })
            });
        });
        settle(&mut rt, 3);
        (rt, clock)
    }

    #[test]
    fn a_quiet_live_window_draws_once_a_minute_without_a_read() {
        use crate::panes::device_approvals::calls::requests;

        let (mut rt, clock) = minute_window();
        let text = |rt: &rune::Runtime<App>, words| {
            rt.elements()
                .iter()
                .any(|el| !el.exiting && el.text.as_ref().is_some_and(|text| text.contains(words)))
        };
        assert!(text(&rt, "resets in 3h 25m"));
        assert!(text(&rt, "Removes its access at"));
        let due = rt
            .wake_deadline()
            .expect("a live window must ask for a minute wake");
        assert!((59.9..60.2).contains(&due), "wake due at {due}");
        let next = clock.get() + 60_000;
        clock.set(next);
        assert!(
            !rt.frame(59.),
            "the quiet live window drew before the minute was up"
        );
        assert_eq!(rt.wake_deadline(), Some(due));
        rt.frame(2.);
        assert_eq!(rt.state.model.now, next);
        assert!(
            text(&rt, "resets in 3h 24m"),
            "the quota countdown stood still"
        );
        assert!(
            text(&rt, "Removes its access soon"),
            "the approval deadline stood still"
        );
        assert!(requests(&rt).is_empty(), "the clock started a read");
        assert!(
            !rt.frame(0.),
            "the minute wake left another frame due immediately"
        );
        assert!(
            rt.wake_deadline()
                .is_some_and(|next| (119.9..121.2).contains(&next))
        );
    }

    #[test]
    fn a_panes_own_due_read_still_goes_out_on_the_minute_wake() {
        use crate::panes::device_approvals::calls::requests;

        let (mut rt, clock) = minute_window();
        assert!(requests(&rt).is_empty());
        // Make the next approvals read due without a view change or another wake.
        rt.state.data.device_approvals.ask_now();
        clock.set(clock.get() + 60_000);
        rt.frame(61.);
        assert_eq!(rt.state.model.now, clock.get());
        rt.frame(0.);
        assert_eq!(
            requests(&rt).iter().map(|(op, _)| *op).collect::<Vec<_>>(),
            [Op::CallosumDeviceApprovalsRead]
        );
    }

    #[test]
    fn a_quiet_sample_window_keeps_its_clock_and_has_no_wake_due() {
        let mut rt = window();
        // A page with nothing on it, so no pane has a reason to draw.
        rt.update(|s, _| crate::pages::scene_add(s, "Blank"));
        assert_eq!(rt.state.view().title(), "Blank");
        crate::screen_tests::settle(&mut rt, 5);
        let start = rt.state.model.now;
        assert_eq!(rt.wake_deadline(), None);
        assert!(!rt.frame(61.));
        assert_eq!(rt.state.model.now, start);
    }

    /// A step log and a context map say in each poll which chat they read, and
    /// no other read of the chat is made for them.
    #[test]
    fn a_step_log_and_a_context_map_read_their_home_and_nothing_beside_it() {
        for component in [Component::StepLog, Component::ContextMap] {
            let mut rt = window();
            crate::live_context_map_scene(&mut rt.state);
            let agent = crate::rail::order(&rt.state.model, None)[0].id.clone();
            let key = rt.state.data.chat_of(&agent).unwrap();
            let show = |rt: &mut rune::Runtime<App>, component| {
                rt.update(|s, _| s.show_pane_alone(agent.clone(), component));
                crate::screen_tests::settle(rt, 2);
                let said = rt.state.chat_screens.said.iter();
                let said: Vec<Key> = said.map(|(_, chat, _)| chat.clone()).collect();
                (said, rt.state.shown_chats(crate::state::FIRST).len())
            };
            assert_eq!(show(&mut rt, component), (vec![key.clone()], 0));
            assert!(rt.state.data.messages(&key, None).is_some());
            assert_eq!(show(&mut rt, Component::Board), (Vec::new(), 0));
            assert!(rt.state.data.messages(&key, None).is_none(), "let go");
        }
    }
}
