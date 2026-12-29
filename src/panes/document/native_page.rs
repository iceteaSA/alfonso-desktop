//! The reader's native child window. Rune lays out the slot; the page-view crate owns the engine.

#[cfg(not(target_os = "linux"))]
use std::sync::Mutex;
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

use alfonso_core::{
    panes::{document as document_rules, page_view as rules, reader as reader_rules},
    wire::page::{self, Bundle},
};
use alfonso_page_view::{NativeView, Rect};
#[cfg(target_os = "linux")]
use alfonso_page_view_client as alfonso_page_view;
use rune::{El, Tx, Waker, col, el, row};

use super::{Opened, draw::button, outside};
use crate::state::{InWindow, Which};
use crate::ui::scale::{S6, S8};
use crate::{
    dialog::Dialog,
    panes::reader::words,
    shown::Shown,
    state::App,
    ui::{REGULAR, SEMIBOLD},
    views::Component,
};

#[cfg(not(target_os = "linux"))]
const PUMP: Duration = Duration::from_millis(16);
pub(crate) const UNAVAILABLE: &str = "The page view isn’t available.";

/// Whether this run was started with `--pages`.
static ASKED: AtomicBool = AtomicBool::new(false);

/// `--pages` on the command line: show pages and videos on a system where
/// the page view has not been measured yet (see [`shows_pages`]).
pub(crate) fn ask_for_pages() {
    ASKED.store(true, Ordering::Relaxed);
}

/// Whether this run shows a page or a video in the system's web view at all.
///
/// A page comes from an agent, so the view is held to rules: the page can't
/// reach this computer or other machines on its local network, can't use
/// WebRTC, and can't use the camera or the microphone. `--page-view-probe`
/// opens a test page in a real window that tries each of those and exits 0
/// only when every attempt was blocked. It has done so on Linux under X11
/// and on macOS (it needs a visible window there: behind a locked screen it
/// gives no verdict). On Windows it has not run yet, so there a page stays
/// behind `--pages`: without it the reader says where the page's source is,
/// as it does with no window. When the probe has exited 0 on a system, add
/// that system to `measured` in [`access`].
fn shows_pages(measured: bool, asked: bool) -> bool {
    measured || asked
}

/// Which slot a native view belongs to.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Id {
    /// The page or video of the document that the Document dialog, or the
    /// Ask dialog's reader, holds, by that document's serial.
    Document(u64),
    /// The page of HTML artifact `artifact` in the Artifacts reader pane
    /// `pane`. Another row picked there is another page, with a view of
    /// its own.
    Reader { pane: u64, artifact: String },
}

impl Id {
    fn key(&self) -> String {
        match self {
            Id::Document(serial) => format!("native-document-{serial}"),
            Id::Reader { pane, artifact } => format!("native-reader-{pane}-{artifact}"),
        }
    }
}

#[derive(Clone)]
enum Input {
    Sealed(page::Source),
    Video(Arc<Bundle>),
    #[cfg(feature = "tooling")]
    Probe,
}

impl Input {
    fn kind(&self) -> rules::Kind {
        match self {
            Self::Sealed(_) => rules::Kind::Page,
            Self::Video(_) => rules::Kind::Video,
            #[cfg(feature = "tooling")]
            Self::Probe => rules::Kind::Page,
        }
    }
}

struct Request {
    input: Input,
    covered: bool,
}

#[derive(Default)]
pub(crate) struct Host {
    drawn: RefCell<HashMap<Id, Request>>,
    last_drawn: RefCell<HashMap<Id, bool>>,
    /// The page each Artifacts reader pane showed when it was last built,
    /// by pane. Rune keeps a pane that did not change without building it
    /// again, so on those frames the pane's slot is missing from `drawn`;
    /// this holds it instead until the pane is built again, which replaces
    /// it, or the pane leaves the view, which removes it ([`keep_reader`]).
    panes: RefCell<HashMap<u64, (Id, Request)>>,
    entries: HashMap<Id, Entry>,
    layout: HashMap<Id, Rect>,
    waker: Option<Waker>,
    #[cfg(test)]
    recording: Option<tests::Recording>,
    #[cfg(feature = "tooling")]
    probe: bool,
}

impl Host {
    pub(crate) fn set_waker(&mut self, wake: Waker) {
        self.waker = Some(wake);
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn waker(&self) -> Option<Waker> {
        self.waker.clone()
    }

    pub(crate) fn begin_draw(&self) {
        self.drawn.borrow_mut().clear();
    }

    pub(crate) fn end_draw(&self) {
        let drawn = self.drawn.borrow();
        let mut last = self.last_drawn.borrow_mut();
        if last.len() != drawn.len()
            || drawn
                .iter()
                .any(|(id, request)| last.get(id) != Some(&request.covered))
        {
            *last = drawn
                .iter()
                .map(|(id, request)| (id.clone(), request.covered))
                .collect();
            if let Some(wake) = &self.waker {
                wake();
            }
        }
    }

    pub(crate) fn close(&mut self) {
        self.entries.clear();
        self.layout.clear();
    }
}

struct Entry {
    state: rules::State<View>,
    pending: Option<mpsc::Receiver<Result<Bundle, String>>>,
    bundle: Option<Arc<Bundle>>,
    question: Option<rules::LinkQuestion>,
    placed: Option<Rect>,
    visible: bool,
}

impl Default for Entry {
    fn default() -> Self {
        Self {
            state: rules::State::Preparing(None),
            pending: None,
            bundle: None,
            question: None,
            placed: None,
            visible: false,
        }
    }
}

impl Entry {
    fn view(&self) -> Option<&View> {
        match &self.state {
            rules::State::Preparing(view) => view.as_ref(),
            rules::State::Showing(view) => Some(view),
            rules::State::Failed(_) => None,
        }
    }

    fn hide(&mut self) {
        if self.visible {
            if let Some(view) = self.view() {
                view.return_keyboard();
                let _ = view.show(false);
            }
            self.visible = false;
        }
    }
}

impl Drop for Entry {
    fn drop(&mut self) {
        if self.visible
            && let Some(view) = self.view()
        {
            view.return_keyboard();
        }
    }
}

// Match every surface variant even when it does not contain a document.
fn document_in(dialog: &Dialog) -> Option<&Opened> {
    match dialog {
        Dialog::Document(view) => Some(view),
        Dialog::Ask(view) => view.document.as_ref(),
        Dialog::Commands(_)
        | Dialog::UsageAccount(_)
        | Dialog::CommandSheet(_)
        | Dialog::ConnectionRules(_)
        | Dialog::SettingsChange
        | Dialog::SettingsProtection(_)
        | Dialog::SettingsApproval(_)
        | Dialog::SettingsReview(_)
        | Dialog::SettingsAdd(_)
        | Dialog::SettingsModel(_)
        | Dialog::Budget(_)
        | Dialog::RunDetail(_)
        | Dialog::RunTranscript(_)
        | Dialog::CatalogReview(_)
        | Dialog::UpdateAll(_)
        | Dialog::BackupRestore(_)
        | Dialog::BackupSetup(_)
        | Dialog::ProjectFolder(_)
        | Dialog::QuickFolder(_)
        | Dialog::Setup(_)
        | Dialog::Update(_)
        | Dialog::Doctor(_)
        | Dialog::DeviceApproval(_)
        | Dialog::Presence(_)
        | Dialog::Model(_)
        | Dialog::ChooseModel(_)
        | Dialog::PlanChange(_)
        | Dialog::PersonaConfig(_)
        | Dialog::StopEverything(_)
        | Dialog::Confirm(_)
        | Dialog::RemoveRegistration(_)
        | Dialog::RemovalReview(_)
        | Dialog::NewRoom(_)
        | Dialog::Note(_)
        | Dialog::RecoveryKey(_)
        | Dialog::RecoveryManage(_)
        | Dialog::RecoveryChoice(_)
        | Dialog::PasskeyFile(_)
        | Dialog::RecoveryImport(_)
        | Dialog::MagicNote(_)
        | Dialog::RenamePage(_)
        | Dialog::RunChart(_)
        | Dialog::Work(_)
        | Dialog::ContextPart(_)
        | Dialog::Step(_)
        | Dialog::Call(_)
        | Dialog::Conversation(_)
        | Dialog::CallWords(_)
        | Dialog::Words(_)
        | Dialog::Room(_)
        | Dialog::Details(_)
        | Dialog::Hire(_)
        | Dialog::Import049(_)
        | Dialog::AddSignIn(_)
        | Dialog::AddServer(_)
        | Dialog::ApproveTools(_)
        | Dialog::PermissionReview(_)
        | Dialog::PermissionConfirm(_)
        | Dialog::LinkQuestion(_)
        | Dialog::PermissionNote(_)
        | Dialog::DeleteHistory(_)
        | Dialog::Versions(_)
        | Dialog::AccountPick(_)
        | Dialog::PersonaEditor(_)
        | Dialog::PersonaDiscard(_)
        | Dialog::PersonaLists(_)
        | Dialog::PersonaOptions(_)
        | Dialog::PersonaInsert(_)
        | Dialog::PersonaPreview(_)
        | Dialog::PersonaSave(_)
        | Dialog::PersonaPublish(_)
        | Dialog::KeyCost(_)
        | Dialog::QuickDelete(_)
        | Dialog::QuickPersonas(_)
        | Dialog::RestartAlfonso(_)
        | Dialog::HarnessProgram(_)
        | Dialog::AddPhone(_)
        | Dialog::AccountRemoval(_)
        | Dialog::PaidChoice(_)
        | Dialog::Restore(_) => None,
    }
}

fn held_document<'a>(s: &'a App, which: impl Which, id: &Id) -> Option<&'a Opened> {
    let Id::Document(serial) = id else {
        return None;
    };
    s.windows
        .get(which)
        .dialog
        .iter()
        .chain(
            s.windows
                .get(which)
                .covered_dialogs
                .iter()
                .map(|(dialog, _)| dialog),
        )
        .filter_map(document_in)
        .find(|view| view.serial == *serial)
}

/// The request reader pane `id` names was last built with, while that pane
/// still shows that page.
fn kept<'a>(kept: &'a HashMap<u64, (Id, Request)>, id: &Id) -> Option<&'a Request> {
    let Id::Reader { pane, .. } = id else {
        return None;
    };
    kept.get(pane)
        .filter(|(held, _)| held == id)
        .map(|(_, request)| request)
}

fn cover(s: &App, which: impl Which, id: &Id, question: bool) -> rules::Cover {
    let reader = matches!(id, Id::Reader { .. });
    let window = s.windows.get(which);
    let dialog = window.close_question.is_some()
        || window.dialog.as_ref().is_some_and(|dialog| match id {
            Id::Document(serial) => document_in(dialog).is_none_or(|view| view.serial != *serial),
            // Every dialog stands over the panes.
            Id::Reader { .. } => true,
        });
    let menu = match &*s.windows.get(which).menu {
        // Anchored reader menus and pointer menus share the same overlay.
        Some(crate::menu::Opened { .. }) => true,
        None => false,
    };
    let panel @ crate::notices_panel::Window { .. } = &*s.windows.get(which).notices_panel;
    let source = match id {
        Id::Document(_) => held_document(s, which, id)
            .is_some_and(|view| view.source_face || view.compare_from.is_some()),
        Id::Reader { .. } => kept(
            &Shown::peek(&s.windows.get(which).native_pages)
                .panes
                .borrow(),
            id,
        )
        .is_none_or(|r| r.covered),
    };
    rules::Cover {
        source,
        dialog,
        // The Approvals panel opens only while no dialog does, so only a
        // page in a pane can stand under it; so do the rail's panels.
        sheet: panel.is_open()
            || (reader
                && (s.windows.get(which).approvals_panel.is_some()
                    || s.windows.get(which).rail_panel.is_open())),
        menu,
        link_question: question,
        arranging: reader && s.windows.get(which).layout.on,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    NoWindow,
    Wayland,
    Window,
}

/// A slot's coordinates are relative to the window drawing that slot. The
/// player or page must be a child of that window, even if another has focus.
fn parent(s: &App, which: impl Which) -> Option<rune::WindowHandle> {
    s.window_place.window_handle(s.windows.number(which))
}

fn access(s: &App, which: impl Which) -> Access {
    if !s.run().has_real_window() {
        return Access::NoWindow;
    }
    #[cfg(test)]
    if let Some(recording) = &s.windows.get(which).native_pages.recording {
        return recording.access;
    }
    #[cfg(feature = "tooling")]
    let probe = s.windows.get(which).native_pages.probe;
    #[cfg(not(feature = "tooling"))]
    let probe = false;
    let measured = cfg!(any(target_os = "linux", target_os = "macos"));
    if !shows_pages(measured, probe || ASKED.load(Ordering::Relaxed)) {
        return Access::NoWindow;
    }
    if parent(s, which).is_none() {
        Access::NoWindow
    } else if s.window_place.uses_wayland() {
        Access::Wayland
    } else {
        Access::Window
    }
}

/// A web page's slot in a document, drawn by the root view inside the
/// Document dialog or the Ask dialog's reader. `Host::drawn` is emptied at
/// the start of each root view and refilled by the slots drawn in it, and the
/// poll hides a page whose slot was not drawn. A slot inside a pane can't
/// work that way: Rune keeps a pane whose state did not change without
/// drawing it again, so on those frames its slot would be missing from
/// `drawn`. The Artifacts reader's page ([`reader_page`]) is kept by its
/// pane instead, in `Host::panes`.
pub(super) fn page(s: &InWindow, view: &Opened) -> El {
    #[cfg(feature = "tooling")]
    if s.window().native_pages.probe {
        return draw(s, Id::Document(view.serial), Input::Probe);
    }
    let source = view.page_source().expect("the document has a Page tab");
    draw(s, Id::Document(view.serial), Input::Sealed(source))
}

/// A video's slot in a document. Drawn only by the root view, for the reason
/// `page` gives.
pub(super) fn document_video(s: &InWindow, serial: u64, bundle: &Arc<Bundle>) -> El {
    draw(s, Id::Document(serial), Input::Video(bundle.clone()))
}

/// Whether this window shows a page in the system's view: none where there
/// is no real window (a window a script drives, a picture drawn with
/// `--scene`, a system the page view is not measured on) or on Wayland.
pub(crate) fn shows_page_view(s: &App, which: impl Which) -> bool {
    access(s, which) == Access::Window
}

/// Why this window shows no page view, in the words a reader with no Page
/// and Source switch shows above the source: Wayland's reason, or none
/// where no particular reason applies.
pub(crate) fn no_page_view_reason(s: &App, which: impl Which) -> Option<&'static str> {
    (access(s, which) == Access::Wayland).then_some(rules::WAYLAND_REASON)
}

fn unavailable(s: &InWindow, id: &Id) -> bool {
    s.window().native_pages.entries.get(id).is_some_and(
        |entry| matches!(&entry.state, rules::State::Failed(reason) if reason == UNAVAILABLE),
    )
}

pub(crate) fn reader_unavailable(s: &InWindow, pane: u64, artifact: &str) -> bool {
    unavailable(
        s,
        &Id::Reader {
            pane,
            artifact: artifact.to_owned(),
        },
    )
}

pub(super) fn document_unavailable(s: &InWindow, serial: u64) -> bool {
    unavailable(s, &Id::Document(serial))
}

/// Records, as reader pane `pane` is built, the page it shows: HTML artifact
/// `artifact`, turned to Source when `source` is set, or none. Every build
/// of the pane calls this once, so a build replaces what the last one
/// recorded; on frames Rune keeps the pane without building it, the record
/// stands, and the poll places and shows the page from it. The poll
/// removes the record of a pane that left the view. Under Source the page's
/// view is hidden but kept, so turning back to Page shows it without
/// sealing the page again.
pub(crate) fn keep_reader(s: &App, which: impl Which, pane: u64, page: Option<(&str, bool)>) {
    let host = &s.windows.get(which).native_pages;
    let mut kept = host.panes.borrow_mut();
    let held = kept.get(&pane);
    let same = match (held, page) {
        (None, None) => true,
        (Some((Id::Reader { artifact: held, .. }, request)), Some((artifact, source))) => {
            held == artifact && request.covered == source
        }
        _ => false,
    };
    if same {
        return;
    }
    match page {
        Some((artifact, source)) => {
            let id = Id::Reader {
                pane,
                artifact: artifact.to_owned(),
            };
            let input = Input::Sealed(page::Source::Artifact {
                artifact: artifact.to_owned(),
            });
            let covered = source;
            kept.insert(pane, (id, Request { input, covered }));
        }
        None => {
            kept.remove(&pane);
        }
    }
    drop(kept);
    // The poll makes, shows or hides the view; a draw only records.
    if let Some(wake) = &host.waker {
        wake();
    }
}

/// The page of HTML artifact `artifact` in reader pane `pane`, under its
/// notes (scripts off, files left out; `alfonso_core::panes::page_view::notes`),
/// and records it as the page the pane shows.
/// Only where a page can show ([`shows_page_view`]).
pub(crate) fn reader_page(s: &InWindow, pane: u64, artifact: &str) -> El {
    keep_reader(s, s.id(), pane, Some((artifact, false)));
    let input = Input::Sealed(page::Source::Artifact {
        artifact: artifact.to_owned(),
    });
    let id = Id::Reader {
        pane,
        artifact: artifact.to_owned(),
    };
    draw(s, id, input)
}

fn draw(s: &InWindow, id: Id, input: Input) -> El {
    let window = s.id();
    let entry = s.windows.get(window).native_pages.entries.get(&id);
    let question = entry.and_then(|entry| entry.question.as_ref());
    let access = access(s, s.id());
    let kind = input.kind();
    let reader = matches!(id, Id::Reader { .. });
    // The reader says what it says of any file being read until the page
    // and its files are read, then that the view is being made.
    let reading = reader
        && entry.is_none_or(|entry| {
            entry.bundle.is_none() && matches!(entry.state, rules::State::Preparing(None))
        });
    let message = match (access, kind) {
        (Access::NoWindow, rules::Kind::Page) => Some(document_rules::PAGE_SOURCE_FALLBACK.into()),
        (Access::NoWindow, rules::Kind::Video) => Some(document_rules::NO_VIDEO.into()),
        (Access::Wayland, _) => Some(rules::WAYLAND.into()),
        (Access::Window, _) if reading => Some(reader_rules::READING.into()),
        (Access::Window, _) => match entry {
            Some(entry) => entry.state.words(kind),
            None => Some(kind.preparing()),
        },
    };
    let mut slot = el().key(id.key()).w_full().grow(1.).min_h(0.).min_w(0.);
    if access == Access::Window {
        // A reader pane's request is kept by the pane (`keep_reader`), not
        // by the frame: a kept pane draws nothing on its frames.
        if !reader {
            let covered = cover(s, s.id(), &id, question.is_some()).hides();
            s.windows
                .get(window)
                .native_pages
                .drawn
                .borrow_mut()
                .insert(id.clone(), Request { input, covered });
        }
        if question.is_none() {
            let placed = id.clone();
            slot = slot.on_layout_tx(move |s: &mut App, [x, y, width, height], tx| {
                let rect = Rect {
                    x,
                    y,
                    width,
                    height,
                    scale: tx.scale(),
                };
                // Where the view stands is drawn by no pane or dialog, so
                // recording it rebuilds none of them.
                let layout =
                    &mut Shown::quiet(&mut s.windows.get_mut(tx.window_key()).native_pages).layout;
                if layout.insert(placed.clone(), rect) != Some(rect) {
                    tx.wake_after(Duration::ZERO);
                }
                tx.live_only();
            });
        } else {
            // The bar takes some of the body's height. Never place the native
            // view at the shorter rectangle as the bar goes away.
            slot = slot.key(format!("{}-link-question", id.key()));
        }
    }
    let palette = &s.palette;
    let notes = entry
        .and_then(|entry| entry.bundle.as_deref())
        .filter(|_| kind == rules::Kind::Page)
        .into_iter()
        .flat_map(rules::notes)
        .flatten();
    col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .min_w(0.)
        .children(notes.map(|note| {
            words(note, 11.5, REGULAR, palette.ink_3)
                .wrap_anywhere()
                .px(14.)
                .py(S6)
        }))
        .children(question.map(|question| link_bar(s, id, question)))
        .child(slot.children(message.map(|message| {
            words(message, 13., REGULAR, palette.ink_2)
                .wrap_anywhere()
                .padding(14.)
        })))
}

fn link_bar(s: &App, id: Id, question: &rules::LinkQuestion) -> El {
    let p = &s.palette;
    let answer = |key: &'static str, choice: rules::LinkAnswer| {
        let id = id.clone();
        button(s, key, choice.label(), Some(choice.label())).on_press(
            move |s: &mut App, tx: &mut Tx| {
                let url = s
                    .windows
                    .get_mut(tx.window_key())
                    .native_pages
                    .entries
                    .get_mut(&id)
                    .and_then(|entry| entry.question.take())
                    .and_then(|question| question.answer(choice).map(str::to_owned));
                if let Some(url) = url {
                    outside::web(s, url, tx);
                }
            },
        )
    };
    col()
        .gap(S8)
        .padding(14.)
        .border_sides([0., 0., 1., 0.], p.rule)
        .border_layout()
        .child(words(question.heading(), 13.5, SEMIBOLD, p.ink).wrap_anywhere())
        .child(words(question.url().to_owned(), 12., REGULAR, p.ink_3).wrap_anywhere())
        .child(
            row()
                .gap(S8)
                .child(answer("page-open-link", rules::LinkAnswer::Open))
                .child(answer("page-stay", rules::LinkAnswer::Stay)),
        )
}

// The native backend is the only branch that sees a window handle. The
// recorder implements the same operations without constructing a web view.
enum View {
    Native {
        view: Box<NativeView>,
        #[cfg(not(target_os = "linux"))]
        asked: Arc<Mutex<Option<String>>>,
    },
    #[cfg(feature = "tooling")]
    Measurement(Box<alfonso_page_view::Measurement>),
    #[cfg(test)]
    Recorded(tests::Recorded),
}

impl View {
    fn poll_ready(&mut self) -> Result<bool, String> {
        match self {
            Self::Native { view, .. } => view.poll_ready(),
            #[cfg(feature = "tooling")]
            Self::Measurement(probe) => probe.poll_ready(),
            #[cfg(test)]
            Self::Recorded(_) => Ok(true),
        }
    }

    fn native(&self) -> Option<&NativeView> {
        match self {
            Self::Native { view, .. } => Some(view),
            #[cfg(feature = "tooling")]
            Self::Measurement(probe) => Some(probe.view()),
            #[cfg(test)]
            Self::Recorded(_) => None,
        }
    }

    fn place(&self, at: Rect) -> Result<(), String> {
        #[cfg(test)]
        if let Self::Recorded(view) = self {
            view.record(tests::Call::Place(at));
        }
        self.native().map_or(Ok(()), |view| view.place(at))
    }

    fn show(&self, visible: bool) -> Result<(), String> {
        #[cfg(test)]
        if let Self::Recorded(view) = self {
            view.record(if visible {
                tests::Call::Show
            } else {
                tests::Call::Hide
            });
        }
        self.native()
            .map_or(Ok(()), |view| view.set_visible(visible))
    }

    fn return_keyboard(&self) {
        #[cfg(test)]
        if let Self::Recorded(view) = self {
            view.record(tests::Call::ReturnKeyboard);
        }
        if let Some(view) = self.native() {
            view.return_keyboard();
        }
    }

    fn take_keyboard_return(&self) -> bool {
        #[cfg(test)]
        if let Self::Recorded(view) = self {
            return view.take_keyboard_return();
        }
        self.native().is_some_and(NativeView::take_keyboard_return)
    }

    fn take_link(&self) -> Option<String> {
        match self {
            #[cfg(target_os = "linux")]
            Self::Native { view } => view.take_link(),
            #[cfg(not(target_os = "linux"))]
            Self::Native { asked, .. } => asked.lock().ok()?.take(),
            #[cfg(feature = "tooling")]
            Self::Measurement(_) => None,
            #[cfg(test)]
            Self::Recorded(view) => view.take_link(),
        }
    }

    #[cfg(feature = "tooling")]
    fn report_probe(&mut self) {
        if let Self::Measurement(probe) = self
            && let Some(report) = probe.poll_report()
        {
            report.print();
            std::process::exit(report.code);
        }
    }
}

fn make(
    s: &App,
    which: impl Which,
    id: &Id,
    input: &Input,
    bundle: Option<&Arc<Bundle>>,
    at: Rect,
) -> Result<View, String> {
    #[cfg(test)]
    if let Some(recording) = &s.windows.get(which).native_pages.recording {
        return Ok(View::Recorded(recording.make(id.clone(), bundle, at)));
    }
    #[cfg(not(test))]
    let _ = id;
    let window = parent(s, which).expect("native window was checked");
    #[cfg(feature = "tooling")]
    if matches!(input, Input::Probe) {
        let probe = window.with_raw_handle(|handle| alfonso_page_view::measure(handle, at))??;
        #[cfg(target_os = "linux")]
        if let Some(wake) = s.windows.get(which).native_pages.waker.clone() {
            probe.view().set_keyboard_waker(move || wake());
        }
        return Ok(View::Measurement(Box::new(probe)));
    }
    #[cfg(not(feature = "tooling"))]
    let _ = input;
    let bundle = bundle.expect("native pages open only after their complete bundle arrives");
    #[cfg(target_os = "linux")]
    let view =
        window.with_raw_handle(|handle| alfonso_page_view::make_child(bundle, handle, at))??;
    #[cfg(not(target_os = "linux"))]
    let (links, mut inbox) = tokio::sync::mpsc::unbounded_channel();
    #[cfg(not(target_os = "linux"))]
    let view = window
        .with_raw_handle(|handle| alfonso_page_view::make_child(bundle, links, handle, at))??;
    if let Some(wake) = s.windows.get(which).native_pages.waker.clone() {
        view.set_keyboard_waker(move || wake());
    }
    #[cfg(not(target_os = "linux"))]
    let asked = {
        let asked = Arc::new(Mutex::new(None));
        let report = Arc::clone(&asked);
        let wake = s.windows.get(which).native_pages.waker.clone();
        // The channel closes when the attached view and its delegates are dropped.
        // A link wakes the host without polling while idle on macOS or Windows.
        std::thread::spawn(move || {
            while let Some(url) = inbox.blocking_recv() {
                if let Ok(mut last) = report.lock() {
                    *last = Some(url);
                }
                if let Some(wake) = &wake {
                    wake();
                }
            }
        });
        asked
    };
    Ok(View::Native {
        view: Box::new(view),
        #[cfg(not(target_os = "linux"))]
        asked,
    })
}

/// The paired computer a sealed page is read from: the one that listed its
/// artifact, or its question. None for this computer, and for a file a
/// chat's link names.
fn page_computer<'a>(s: &'a App, source: &page::Source) -> Option<&'a str> {
    match source {
        page::Source::Artifact { artifact } => s.data.artifact_computer(artifact),
        page::Source::Ask { ask, .. } => s.data.asks.computer_of(ask).flatten(),
        page::Source::Path { .. } => None,
    }
}

fn prepare(s: &App, _which: impl Which, entry: &mut Entry, input: &Input) -> Result<bool, String> {
    if let Some(pending) = &entry.pending {
        return match pending.try_recv() {
            Ok(bundle) => {
                entry.pending = None;
                entry.bundle = Some(Arc::new(
                    bundle.map_err(|reason| rules::read_failed(&reason))?,
                ));
                Ok(true)
            }
            Err(mpsc::TryRecvError::Empty) => Ok(false),
            Err(mpsc::TryRecvError::Disconnected) => {
                Err(rules::read_failed(rules::RULES_NOT_APPLIED))
            }
        };
    }
    match input {
        Input::Video(bundle) => entry.bundle = Some(bundle.clone()),
        Input::Sealed(source) => {
            #[cfg(test)]
            if let Some(recording) = &s.windows.get(_which).native_pages.recording {
                recording.sealed.borrow_mut().push(source.clone());
                if let Some(reason) = recording.refused.borrow().as_deref() {
                    return Err(rules::read_failed(reason));
                }
                entry.bundle = Some(recording.page.clone());
                return Ok(true);
            }
            if let Some(live) = &*s.live
                && let Some(conn) = live.files_conn(&s.data, page_computer(s, source))
            {
                let source = source.clone();
                entry.pending =
                    Some(live.document_task(async move { page::fetch(conn, &source).await }));
            }
            return Ok(false);
        }
        #[cfg(feature = "tooling")]
        Input::Probe => {}
    }
    Ok(true)
}

fn turn(
    s: &App,
    id: &Id,
    entry: &mut Entry,
    request: Option<&Request>,
    at: Option<Rect>,
    tx: &mut Tx,
) -> bool {
    #[cfg(target_os = "linux")]
    if let Some(reason) = entry
        .view()
        .and_then(View::native)
        .and_then(NativeView::failure)
    {
        return fail(entry, reason, request);
    }
    let link = entry.view().and_then(View::take_link);
    // The renderer cannot ask from a hidden view or replace the address the
    // reader is already being asked about.
    #[cfg(target_os = "linux")]
    let link = link.filter(|_| {
        entry.visible
            && entry.question.is_none()
            && tx.window_visible()
            && !cover(s, tx.window_key(), id, false).hides()
    });
    let changed = link.is_some();
    if let Some(url) = link {
        entry.question = Some(rules::LinkQuestion::new(url));
    }
    if !tx.window_visible() || cover(s, tx.window_key(), id, entry.question.is_some()).hides() {
        entry.hide();
        return changed;
    }
    let (Some(request), Some(at)) = (
        request.filter(|request| !request.covered),
        at.filter(|at| at.width > 0. && at.height > 0.),
    ) else {
        entry.hide();
        return changed;
    };
    if matches!(entry.state, rules::State::Failed(_)) {
        return changed;
    }
    match turn_visible(s, id, entry, request, at, tx) {
        Ok(advance) => changed || advance,
        Err(reason) => fail(entry, reason, Some(request)),
    }
}

#[cfg_attr(not(feature = "tooling"), allow(unused_variables))]
fn fail(entry: &mut Entry, reason: String, request: Option<&Request>) -> bool {
    #[cfg(feature = "tooling")]
    if request.is_some_and(|request| matches!(request.input, Input::Probe)) {
        println!("probe: {reason}");
        std::process::exit(2);
    }
    entry.hide();
    #[cfg(target_os = "linux")]
    let reason = if entry.bundle.is_some() {
        alfonso_core::log_line!("page view unavailable: {reason:?}");
        entry.question = None;
        UNAVAILABLE.to_owned()
    } else {
        reason
    };
    entry.state = rules::State::Failed(reason);
    true
}

fn turn_visible(
    s: &App,
    id: &Id,
    entry: &mut Entry,
    request: &Request,
    at: Rect,
    tx: &mut Tx,
) -> Result<bool, String> {
    let mut changed = false;
    if matches!(entry.state, rules::State::Preparing(None)) {
        if entry.bundle.is_none() && !prepare(s, tx.window_key(), entry, &request.input)? {
            return Ok(false);
        }
        let view = make(
            s,
            tx.window_key(),
            id,
            &request.input,
            entry.bundle.as_ref(),
            at,
        )?;
        entry.state = rules::State::Preparing(Some(view));
        entry.placed = Some(at);
        changed = true;
    }
    #[cfg(not(target_os = "linux"))]
    let native = entry.view().is_some_and(|view| view.native().is_some());
    if let rules::State::Preparing(Some(view)) = &mut entry.state {
        if !view.poll_ready()? {
            #[cfg(feature = "tooling")]
            view.report_probe();
            #[cfg(not(target_os = "linux"))]
            if native {
                tx.wake_after(PUMP);
            }
            return Ok(changed);
        }
        let rules::State::Preparing(Some(view)) =
            std::mem::replace(&mut entry.state, rules::State::Preparing(None))
        else {
            unreachable!()
        };
        entry.state = rules::State::Showing(view);
        changed = true;
    }
    if let rules::State::Showing(view) = &mut entry.state {
        if entry.visible && view.take_keyboard_return() {
            view.return_keyboard();
            // The native view just handed the keyboard back after an Esc
            // press that Rune never saw. Put keyboard focus where it was in
            // the reader's dialog, or the reader pane, before the page took
            // it, or on the dialog or pane itself when no control in it had
            // the focus.
            let home = match id {
                Id::Document(_) => crate::dialog::SURFACE.to_owned(),
                Id::Reader { pane, .. } => crate::holder::pane_key(*pane),
            };
            let focused = tx
                .focused()
                .filter(|_| tx.focus_within(&home))
                .map_or(home.clone(), str::to_owned);
            // Escape is a key moving focus, so the focus it brings back
            // shows its ring. The window never saw that key, so the app's
            // rule for rings (`crate::ui::focus_ring`) can't tell.
            tx.focus(focused, true);
            changed = true;
        }
        if entry.placed != Some(at) {
            view.place(at)?;
            entry.placed = Some(at);
        }
        if !entry.visible {
            view.show(true)?;
            entry.visible = true;
        }
        #[cfg(feature = "tooling")]
        if matches!(view, View::Measurement(_)) {
            view.report_probe();
            #[cfg(not(target_os = "linux"))]
            tx.wake_after(PUMP);
        }
    }
    Ok(changed)
}

pub(crate) fn poll(s: &mut App, tx: &mut Tx) -> bool {
    let access = access(s, tx.window_key());
    if access != Access::Window {
        #[cfg(feature = "tooling")]
        if s.windows.get(tx.window_key()).native_pages.probe && access == Access::Wayland {
            println!("probe: {}", rules::WAYLAND);
            std::process::exit(2);
        }
        if !s
            .windows
            .get(tx.window_key())
            .native_pages
            .entries
            .is_empty()
            || !s
                .windows
                .get(tx.window_key())
                .native_pages
                .layout
                .is_empty()
        {
            s.windows.get_mut(tx.window_key()).native_pages.close();
        }
        return false;
    }
    forget_readers_out_of_view(s, tx.window_key());
    // No page is drawn or held: nothing to place, show or hide, and taking
    // the empty maps would still be a write.
    if s.windows
        .get(tx.window_key())
        .native_pages
        .entries
        .is_empty()
        && s.windows
            .get(tx.window_key())
            .native_pages
            .layout
            .is_empty()
        && s.windows
            .get(tx.window_key())
            .native_pages
            .drawn
            .borrow()
            .is_empty()
        && s.windows
            .get(tx.window_key())
            .native_pages
            .panes
            .borrow()
            .is_empty()
    {
        return false;
    }
    // Taken and put back quietly: a reader pane draws the entries' words,
    // and Rune keeps that pane between frames only while nothing it draws
    // changed. The poll marks them changed when a turn says so.
    let host = Shown::quiet(&mut s.windows.get_mut(tx.window_key()).native_pages);
    let mut entries = std::mem::take(&mut host.entries);
    let mut layout = std::mem::take(&mut host.layout);
    let host = Shown::peek(&s.windows.get(tx.window_key()).native_pages);
    let drawn = host.drawn.borrow();
    let kept_by_panes = host.panes.borrow();
    let request = |id: &Id| drawn.get(id).or_else(|| kept(&kept_by_panes, id));
    let retained = |id: &Id| {
        held_document(s, tx.window_key(), id).is_some() || kept(&kept_by_panes, id).is_some()
    };
    entries.retain(|id, _| retained(id));
    // A reader's slot is drawn only while its page is not under Source. A
    // document in a dialog that another covers stays drawn where it stood
    // (`dialog::stack`), but Rune keeps that dialog without building it
    // again, so its slot can be missing from `drawn`, also on the frame the
    // dialog over it closes, before the window is built again. Rune reports
    // a slot's place only when it moves, so a held document keeps its place
    // until it closes; a slot drawn anew reports its place again anyway.
    layout.retain(|id, _| {
        held_document(s, tx.window_key(), id).is_some()
            || request(id).is_some_and(|r| drawn.contains_key(id) || !r.covered)
    });
    let kept_ids = kept_by_panes.values().map(|(id, _)| id);
    for id in drawn.keys().filter(|id| retained(id)).chain(kept_ids) {
        entries.entry(id.clone()).or_default();
    }
    let mut changed = false;
    for (id, entry) in &mut entries {
        changed |= turn(s, id, entry, request(id), layout.get(id).copied(), tx);
        if entry.question.is_some() {
            layout.remove(id);
        }
    }
    drop(kept_by_panes);
    drop(drawn);
    Shown::apply(
        &mut s.windows.get_mut(tx.window_key()).native_pages,
        |host| {
            host.entries = entries;
            host.layout = layout;
            changed
        },
    );
    changed
}

/// Forgets the page of each reader pane that left what the window draws:
/// closed, on a page not showing, turned to another component, hidden by
/// zoom, or under the notice that stands in for every pane while Alfonso
/// waits to open itself again. A page that takes the whole window keeps them
/// for when it goes.
fn forget_readers_out_of_view(s: &App, which: impl Which) {
    let host = Shown::peek(&s.windows.get(which).native_pages);
    if host.panes.borrow().is_empty() {
        return;
    }
    let shown: Vec<u64> = if crate::module_health::replaces_view(s, which) {
        Vec::new()
    } else {
        s.shown_panes(which)
            .into_iter()
            .filter(|(_, component)| *component == Component::Reader)
            .map(|(pane, _)| pane)
            .collect()
    };
    host.panes
        .borrow_mut()
        .retain(|pane, _| shown.contains(pane));
}

/// Opens a long-named sample page or its source without reading any live data.
pub(crate) fn scene(s: &mut App, source: bool) {
    let long = "PlantingPlanReleaseCandidateSeptemberAfterTheRain".repeat(5);
    let path = format!("/Work/{long}/{long}.html");
    let html = format!("<!doctype html>\n<title>{long}</title>\n<h1>{long}</h1>\n");
    s.documents.samples.insert(
        path.clone(),
        super::read::Reply::File(html.into_bytes().into()),
    );
    super::open(s, super::scenes::file(&path, None, true), None);
    if let Some(view) = super::active_mut(&mut s.windows.get_mut(s.windows.first_id()).dialog) {
        view.source_face = source;
    }
}

#[cfg(feature = "tooling")]
pub(crate) fn probe(s: &mut App, which: impl Which) {
    use alfonso_core::history::Document;

    s.windows.get_mut(which).native_pages.probe = true;
    super::open(
        s,
        Document::File {
            path: "page-view-probe.html".into(),
            line: None,
            last_line: None,
            from: Some(("sample".into(), "page-view-probe".into())),
        },
        None,
    );
}

#[cfg(all(test, tests_in = "document"))]
mod reader_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::HashSet, rc::Rc};

    use alfonso_core::{gate::Gate, wire::page::Network};
    use rune::{Key, KeyEvent, Mods, PointerPress, Runtime};

    use crate::instance::Run;
    use crate::screen_tests::{click, rect_of, settle, top_of, window_of};
    use crate::state::Options;

    const HTML: &str = "<!doctype html>\n<h1>Plants for spring</h1>";
    const URL: &str = "https://example.org/garden?spring";
    use super::super::scenes::{VIDEO, sample_video};

    /// A dialog that needs nothing read or set up, to open over the reader:
    /// a question whose confirming press does nothing.
    pub(super) fn a_question() -> Dialog {
        Dialog::Confirm(crate::dialog::Confirmation {
            title: "Leave the page?".into(),
            detail: "Nothing changes.".into(),
            cancel: "Stay",
            confirm: "Leave",
            action: Box::new(|_, _| {}),
        })
    }

    #[derive(Debug, PartialEq)]
    pub(super) enum Call {
        Make(Rect, String, Option<Vec<u8>>),
        Place(Rect),
        Show,
        Hide,
        ReturnKeyboard,
        Drop,
    }

    #[derive(Clone)]
    pub(super) struct Recording {
        pub(super) access: Access,
        pub(super) page: Arc<Bundle>,
        /// Every page the host was asked to seal, in order.
        pub(super) sealed: Rc<RefCell<Vec<page::Source>>>,
        /// Why sealing fails, when it is to fail.
        pub(super) refused: Rc<RefCell<Option<String>>>,
        calls: Rc<RefCell<Vec<(Id, Call)>>>,
        pub(super) links: Rc<RefCell<HashMap<Id, String>>>,
        pub(super) keyboard: Rc<RefCell<HashSet<Id>>>,
    }

    impl Recording {
        pub(super) fn new(access: Access) -> Self {
            Self {
                access,
                page: Arc::new(Bundle::from_files(
                    "index.html",
                    Network::Yes,
                    [(
                        "index.html".into(),
                        "text/html".into(),
                        HTML.as_bytes().to_vec(),
                    )],
                )),
                sealed: Default::default(),
                refused: Default::default(),
                calls: Default::default(),
                links: Default::default(),
                keyboard: Default::default(),
            }
        }

        pub(super) fn make(&self, id: Id, bundle: Option<&Arc<Bundle>>, rect: Rect) -> Recorded {
            let view = Recorded {
                id,
                recording: self.clone(),
            };
            let bundle = bundle.expect("a recorder always receives a bundle");
            view.record(Call::Make(
                rect,
                bundle.entry.clone(),
                bundle.serve("/video").map(|file| file.bytes.to_vec()),
            ));
            view
        }

        pub(super) fn drain(&self) -> Vec<Call> {
            self.calls
                .take()
                .into_iter()
                .map(|(_, call)| call)
                .collect()
        }
    }

    pub(super) struct Recorded {
        id: Id,
        recording: Recording,
    }

    impl Recorded {
        pub(super) fn record(&self, call: Call) {
            self.recording
                .calls
                .borrow_mut()
                .push((self.id.clone(), call));
        }

        pub(super) fn take_link(&self) -> Option<String> {
            self.recording.links.borrow_mut().remove(&self.id)
        }

        pub(super) fn take_keyboard_return(&self) -> bool {
            self.recording.keyboard.borrow_mut().remove(&self.id)
        }
    }

    impl Drop for Recorded {
        fn drop(&mut self) {
            self.record(Call::Drop);
        }
    }

    fn classified_window(run: Run) -> Runtime<App> {
        let size = (1440., 960.);
        let options = Options {
            sample: true,
            ..Options::default()
        };
        crate::app()
            .init(move || App::with_clock(options, None, run, run.clock(true)))
            .headless_runtime(size, rune::Env::new(false, 1.))
    }

    fn open_page(rt: &mut Runtime<App>, access: Access) -> (Id, Recording) {
        let recording = Recording::new(access);
        rt.update(|s, tx| {
            s.windows.get_mut(tx.window_key()).native_pages.recording = Some(recording.clone());
            let name = "/Work/garden/spring.html";
            s.documents.samples.insert(
                name.into(),
                super::super::read::Reply::File(HTML.as_bytes().to_vec().into()),
            );
            super::super::open(s, super::super::scenes::file(name, None, true), Some(tx));
        });
        settle(rt, 8);
        (
            Id::Document(
                super::super::active(&rt.state, crate::state::FIRST)
                    .unwrap()
                    .serial,
            ),
            recording,
        )
    }

    fn hit(rt: &mut Runtime<App>, key: &str) {
        let rect = rect_of(rt, key).unwrap_or_else(|| panic!("missing {key}"));
        click(rt, rect);
        settle(rt, 5);
    }

    fn escape(rt: &mut Runtime<App>) {
        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        settle(rt, 5);
    }

    #[test]
    fn returned_keyboard_restores_reader_focus_without_closing_it() {
        let mut rt = window_of((1440., 960.));
        let (id, recording) = open_page(&mut rt, Access::Window);
        recording.drain();

        rt.update(|_, tx| tx.focus(crate::dialog::SURFACE, false));
        rt.update(|_, tx| {
            assert_eq!(tx.focused(), Some(crate::dialog::SURFACE));
            assert!(!tx.focus_visible());
        });
        recording.keyboard.borrow_mut().insert(id.clone());
        settle(&mut rt, 5);
        rt.update(|_, tx| {
            assert_eq!(tx.focused(), Some(crate::dialog::SURFACE));
            assert!(
                tx.focus_visible(),
                "the returned keyboard resumes keyboard focus at the reader"
            );
        });
        assert_eq!(recording.drain(), vec![Call::ReturnKeyboard]);

        rt.key(KeyEvent {
            key: Key::Tab,
            mods: Mods::default(),
        });
        settle(&mut rt, 5);
        let mut reader_control = None;
        rt.update(|_, tx| {
            assert!(tx.focus_within(crate::dialog::SURFACE));
            assert_ne!(tx.focused(), Some(crate::dialog::SURFACE));
            reader_control = tx.focused().map(str::to_owned);
        });
        recording.keyboard.borrow_mut().insert(id);
        settle(&mut rt, 5);
        rt.update(|_, tx| assert_eq!(tx.focused(), reader_control.as_deref()));
        assert_eq!(recording.drain(), vec![Call::ReturnKeyboard]);
        assert!(super::super::active(&rt.state, crate::state::FIRST).is_some());
        escape(&mut rt);
        assert!(super::super::active(&rt.state, crate::state::FIRST).is_none());
    }

    fn rect(rt: &Runtime<App>, id: &Id, scale: f32) -> Rect {
        let [x, y, width, height] = rect_of(rt, &id.key()).unwrap();
        Rect {
            x,
            y,
            width,
            height,
            scale,
        }
    }

    fn same_rect(actual: Rect, drawn: Rect) {
        // Element inspection snaps to 1/64 of a point; the callback reports
        // the layout rectangle before that rounding.
        for (actual, drawn) in [
            (actual.x, drawn.x),
            (actual.y, drawn.y),
            (actual.width, drawn.width),
            (actual.height, drawn.height),
        ] {
            assert!(
                (actual - drawn).abs() < 0.02,
                "host {actual} vs drawn {drawn}"
            );
        }
        assert_eq!(actual.scale, drawn.scale);
    }

    #[test]
    fn page_face_makes_one_view_at_the_body_and_only_moves_it_when_the_dialog_resizes() {
        let mut rt = window_of((1440., 960.));
        let (id, host) = open_page(&mut rt, Access::Window);
        let first = rect(&rt, &id, 1.);
        assert!(first.width > 100. && first.height > 100.);
        let calls = host.drain();
        let [Call::Make(at, entry, None), Call::Show] = calls.as_slice() else {
            panic!("first draw: {calls:?}")
        };
        assert_eq!(entry, "index.html");
        same_rect(*at, first);
        settle(&mut rt, 5);
        assert_eq!(host.drain(), []);
        rt.set_viewport((850., 820.), 1.5);
        settle(&mut rt, 8);
        let resized = rect(&rt, &id, 1.5);
        assert_ne!((first.x, first.y), (resized.x, resized.y));
        assert_ne!((first.width, first.height), (resized.width, resized.height));
        let calls = host.drain();
        let [Call::Place(at)] = calls.as_slice() else {
            panic!("resizing: {calls:?}")
        };
        same_rect(*at, resized);
        settle(&mut rt, 5);
        assert_eq!(host.drain(), []);
    }

    #[test]
    fn covering_the_page_hides_it_and_returns_the_keyboard_until_the_cover_leaves() {
        let mut rt = window_of((1440., 960.));
        let (id, host) = open_page(&mut rt, Access::Window);
        host.drain();
        let menu = super::super::draw::file_menu_key(
            super::super::active(&rt.state, crate::state::FIRST).unwrap(),
        );
        hit(&mut rt, &menu);
        assert!(rt.state.windows.first().menu.is_some());
        assert_eq!(
            host.drain(),
            [Call::ReturnKeyboard, Call::Hide],
            "reader menu"
        );
        escape(&mut rt);
        assert_eq!(host.drain(), [Call::Show], "reader menu closed");
        rt.update(|s, tx| {
            crate::menu::Opened::show_at(
                s,
                tx,
                PointerPress { x: 280., y: 190. },
                "Context",
                [alfonso_core::menus::Row::Command(())],
                |()| crate::menu::Item::action("Action", |_, _| {}),
            )
        });
        settle(&mut rt, 5);
        assert_eq!(
            host.drain(),
            [Call::ReturnKeyboard, Call::Hide],
            "right-click menu"
        );
        escape(&mut rt);
        assert_eq!(host.drain(), [Call::Show]);
        rt.update(|s, tx| {
            s.cover_with_reader(
                tx.window_key(),
                a_question(),
                tx.focused().map(str::to_owned),
            )
        });
        settle(&mut rt, 5);
        assert_eq!(
            host.drain(),
            [Call::ReturnKeyboard, Call::Hide],
            "higher dialog retains page"
        );
        escape(&mut rt);
        assert_eq!(host.drain(), [Call::Show]);
        rt.update(|s, tx| crate::notices_panel::reveal(s, 1, tx));
        settle(&mut rt, 5);
        assert_eq!(
            host.drain(),
            [Call::ReturnKeyboard, Call::Hide],
            "Notices panel"
        );
        rt.update(crate::notices_panel::toggle);
        settle(&mut rt, 5);
        assert_eq!(host.drain(), [Call::Show]);
        host.links.borrow_mut().insert(id, URL.into());
        settle(&mut rt, 5);
        assert_eq!(
            host.drain(),
            [Call::ReturnKeyboard, Call::Hide],
            "link question"
        );
        hit(&mut rt, "page-stay");
        assert_eq!(host.drain().last(), Some(&Call::Show));
        hit(&mut rt, "document-face-Source");
        assert_eq!(host.drain(), [Call::ReturnKeyboard, Call::Hide], "Source");
        hit(&mut rt, "document-face-Page");
        assert_eq!(host.drain(), [Call::Show]);
        escape(&mut rt);
        assert_eq!(
            host.drain(),
            [Call::ReturnKeyboard, Call::Drop],
            "reader closed"
        );
    }

    /// A dialog opened over the reader leaves the reader drawn beneath it,
    /// with the page's slot where it stood. The page's own view would paint
    /// over the dialog on top, so it stays hidden however many frames pass,
    /// and shows again where it stood, without being made or moved again,
    /// once that dialog closes.
    #[test]
    fn a_page_in_a_covered_reader_stays_hidden_until_the_dialog_over_it_closes() {
        let mut rt = window_of((1440., 960.));
        let (id, host) = open_page(&mut rt, Access::Window);
        let placed = rect(&rt, &id, 1.);
        host.drain();
        rt.update(|s, tx| {
            s.cover_with_reader(
                tx.window_key(),
                a_question(),
                tx.focused().map(str::to_owned),
            )
        });
        settle(&mut rt, 5);
        assert!(matches!(
            &*rt.state.windows.first().dialog,
            Some(Dialog::Confirm(_))
        ));
        same_rect(rect(&rt, &id, 1.), placed);
        assert_eq!(host.drain(), [Call::ReturnKeyboard, Call::Hide]);
        settle(&mut rt, 10);
        assert_eq!(host.drain(), [], "hidden while covered");
        // A change behind the dialogs builds the window again but keeps the
        // covered reader as it was, so no new build draws its slot. A debug
        // build of Rune builds a kept dialog once more to compare it, which
        // draws the slot after all, so only a release build shows that the
        // page's place outlives the frames its slot isn't drawn in.
        rt.update(|s, _| *s.notifications_off = !*s.notifications_off);
        settle(&mut rt, 5);
        assert_eq!(host.drain(), [], "hidden after a change behind");
        escape(&mut rt);
        assert!(super::super::active(&rt.state, crate::state::FIRST).is_some());
        assert_eq!(
            host.drain(),
            [Call::Show],
            "shown where it stood once the dialog over it closed"
        );
    }

    #[test]
    fn the_doctor_hides_the_native_page_view() {
        let mut rt = window_of((1440., 960.));
        let (id, host) = open_page(&mut rt, Access::Window);
        host.drain();
        rt.update(|s, _| crate::dialog::doctor::scenes::show(s, "doctor-checking"));
        settle(&mut rt, 4);
        assert!(matches!(
            &*rt.state.windows.first().dialog,
            Some(Dialog::Doctor(_))
        ));
        assert!(
            cover(&rt.state, crate::state::FIRST, &id, false).hides(),
            "the doctor must cover a native page child"
        );
        assert_eq!(host.drain(), [Call::ReturnKeyboard, Call::Drop]);
    }

    #[test]
    fn a_page_link_uses_cores_question_and_only_open_asks_for_the_browser() {
        let mut rt = window_of((1440., 960.));
        let (id, host) = open_page(&mut rt, Access::Window);
        rt.update(|s, _| {
            *s.windows.first_mut().gate = Gate::settled(crate::gate::now(s));
            s.documents.outside = Some(Vec::new());
        });
        for (key, opened) in [("page-stay", false), ("page-open-link", true)] {
            host.links.borrow_mut().insert(id.clone(), URL.into());
            settle(&mut rt, 5);
            assert!(top_of(&rt, "The page links to example.org").is_some());
            assert!(top_of(&rt, URL).is_some());
            assert!(top_of(&rt, rules::LinkAnswer::Open.label()).is_some());
            assert!(top_of(&rt, rules::LinkAnswer::Stay.label()).is_some());
            hit(&mut rt, key);
            assert!(top_of(&rt, "The page links to example.org").is_none());
            let asked = rt.state.documents.outside.as_ref().unwrap();
            if opened {
                assert_eq!(asked, &[outside::Action::Web(URL.into())]);
            } else {
                assert!(asked.is_empty());
            }
            assert!(super::super::active(&rt.state, crate::state::FIRST).is_some());
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_page_link_cannot_replace_the_address_in_an_open_question() {
        let mut rt = window_of((1440., 960.));
        let (id, host) = open_page(&mut rt, Access::Window);
        rt.update(|s, _| {
            *s.windows.first_mut().gate = Gate::settled(crate::gate::now(s));
            s.documents.outside = Some(Vec::new());
        });
        host.links.borrow_mut().insert(id.clone(), URL.into());
        settle(&mut rt, 5);
        assert!(top_of(&rt, URL).is_some());

        let second = "https://example.net/replacement";
        host.links.borrow_mut().insert(id, second.into());
        settle(&mut rt, 5);
        assert!(
            top_of(&rt, URL).is_some(),
            "the shown address changed before the answer"
        );
        assert!(top_of(&rt, second).is_none());
        hit(&mut rt, "page-open-link");
        assert_eq!(
            rt.state.documents.outside.as_ref().unwrap(),
            &[outside::Action::Web(URL.into())]
        );
    }

    #[test]
    fn the_review_window_hosts_native_pages_but_does_not_open_their_links() {
        // The recorded host stands in for a real window; the sample needs no daemon.
        let mut rt = classified_window(Run::classify(true, false, false, false, true));
        let (id, host) = open_page(&mut rt, Access::Window);
        assert!(
            matches!(&host.drain()[..], [Call::Make(..), Call::Show]),
            "the review window did not mount the native page"
        );
        rt.update(|s, _| s.documents.outside = Some(Vec::new()));
        host.links.borrow_mut().insert(id, URL.into());
        settle(&mut rt, 5);
        assert!(top_of(&rt, "The page links to example.org").is_some());
        hit(&mut rt, "page-open-link");
        assert!(top_of(&rt, "The page links to example.org").is_none());
        assert!(
            rt.state.documents.outside.as_ref().unwrap().is_empty(),
            "the review window asked the browser to open a page link"
        );
    }

    #[test]
    fn a_video_in_the_second_window_attaches_to_that_window() {
        let (mut rt, second) = crate::screen_tests::window_draws::two_windows();
        let first_host = Recording::new(Access::Window);
        let second_host = Recording::new(Access::Window);
        rt.update(|s, tx| {
            s.windows.get_mut(tx.window_key()).native_pages.recording = Some(first_host.clone());
        });
        rt.with_window(&second, |window| {
            window.update(|s, tx| {
                let handle = parent(s, tx.window_key()).expect("second window handle");
                assert_eq!(handle.key(), second, "video attached to another window");
                s.windows.get_mut(tx.window_key()).native_pages.recording =
                    Some(second_host.clone());
                super::super::open(s, sample_video(), Some(tx));
            });
            settle(window, 7);
        })
        .expect("second window is open");
        settle(&mut rt, 3);
        let calls = second_host.drain();
        assert!(
            matches!(&calls[..], [Call::Make(_, _, Some(bytes)), Call::Show] if bytes == VIDEO),
            "second window calls: {calls:?}"
        );
        assert!(
            first_host.drain().is_empty(),
            "the other window must not host the video"
        );
    }

    #[test]
    fn the_document_dialog_sends_a_video_player_bundle_to_the_host() {
        let mut rt = window_of((1440., 960.));
        let host = Recording::new(Access::Window);
        rt.update(|s, tx| {
            s.windows.get_mut(tx.window_key()).native_pages.recording = Some(host.clone());
            super::super::open(s, sample_video(), Some(tx))
        });
        settle(&mut rt, 7);
        let calls = host.drain();
        assert!(
            matches!(&calls[..], [Call::Make(Rect { width, height, .. }, entry, Some(video)), Call::Show] if *width > 50. && *height > 50. && entry == "index.html" && video == VIDEO),
            "document calls: {calls:?}"
        );
    }

    #[test]
    fn an_inline_video_artifact_shows_cores_refusal_and_never_asks_the_host() {
        use alfonso_core::wire::artifacts::{self, Address, Listing};

        let mut rt = window_of((1440., 960.));
        let host = Recording::new(Access::Window);
        rt.update(|s, _| {
            s.windows.first_mut().native_pages.recording = Some(host.clone());
            s.model.source = alfonso_core::model::Source::Live;
            s.show_view_keyed("Artifacts");
            let key = crate::panes::artifacts::place_key(s, crate::state::FIRST);
            let id = "art_video";
            let record = serde_json::from_value(serde_json::json!({
                "artifact_id": id, "title": "spring-video.mp4", "kind": "file",
                "mime": "video/mp4", "byte_count": VIDEO.len(), "created_at": 1,
            }))
            .expect("video artifact record");
            let mut listing = Listing::default();
            listing.rows = artifacts::rows(vec![record], Vec::new(), &[]);
            listing.read = true;
            s.data.artifacts.by_agent.insert(key.clone(), listing);
            s.data.artifacts.set_content(
                Address::Artifact(id.into()).key(),
                super::super::scenes::content("video/mp4", VIDEO.to_vec()),
            );
            s.windows.first_mut().panes.artifacts.pick(&key, id);
        });
        settle(&mut rt, 8);
        assert!(
            top_of(
                &rt,
                "This file is a video, 30 B, which can’t be shown here yet."
            )
            .is_some()
        );
        assert_eq!(
            host.drain(),
            [],
            "the Artifacts pane must never open a video player"
        );
    }

    #[test]
    fn a_scripted_window_never_asks_the_host_and_source_still_works() {
        let mut rt = classified_window(Run::classify(true, false, true, false, false));
        let (_, host) = open_page(&mut rt, Access::Window);
        assert_eq!(
            host.drain(),
            [],
            "a scripted window must never ask the host"
        );
        assert!(top_of(&rt, document_rules::PAGE_SOURCE_FALLBACK).is_some());
        hit(&mut rt, "document-face-Source");
        assert!(rt.elements().iter().any(|e| {
            e.text
                .as_deref()
                .is_some_and(|text| text.starts_with("<!doctype html>"))
        }));
        assert_eq!(host.drain(), []);
    }

    #[test]
    fn wayland_never_asks_the_host_and_says_why() {
        let mut rt = window_of((1440., 960.));
        let (_, host) = open_page(&mut rt, Access::Wayland);
        assert!(top_of(&rt, rules::WAYLAND).is_some());
        assert_eq!(host.drain(), []);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn page_view_helper_failure_reveals_source_without_technical_details() {
        let mut rt = window_of((1440., 960.));
        let (id, host) = open_page(&mut rt, Access::Window);
        assert!(matches!(&host.drain()[..], [Call::Make(..), Call::Show]));
        let detail = "helper stdout closed unexpectedly";
        rt.update(|s, _| {
            let entry = s
                .windows
                .first_mut()
                .native_pages
                .entries
                .get_mut(&id)
                .unwrap();
            fail(entry, detail.into(), None);
        });
        settle(&mut rt, 5);
        assert!(top_of(&rt, UNAVAILABLE).is_some());
        assert!(top_of(&rt, detail).is_none());
        assert!(rt.elements().iter().any(|e| {
            e.text
                .as_deref()
                .is_some_and(|text| text.starts_with("<!doctype html>"))
        }));
        assert!(host.drain().contains(&Call::Drop));
    }

    #[test]
    fn a_system_where_the_page_view_is_not_measured_shows_a_page_only_when_asked() {
        assert!(shows_pages(true, false));
        assert!(shows_pages(false, true));
        assert!(!shows_pages(false, false));
    }

    #[test]
    fn the_app_uses_the_shared_page_view_and_cannot_run_a_page_script() {
        use std::{fs, path::Path};

        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let names = [
            concat!("w", "ry"),
            concat!("lb-", "w", "ry"),
            concat!("gpui-", "web", "view"),
            concat!("webkit", "2gtk"),
            concat!("objc2-web-", "kit"),
            concat!("webview2-", "com"),
            concat!("tao", "-webview"),
        ];
        // Each as the manifest and as the code writes it.
        let names: Vec<String> = names
            .iter()
            .flat_map(|name| [(*name).to_owned(), name.replace('-', "_")])
            .collect();
        let read = |path: &Path| fs::read_to_string(path).unwrap();
        let manifest = read(&root.join("Cargo.toml"));
        assert!(
            manifest
                .lines()
                .any(|line| line.starts_with("alfonso-page-view =")
                    && line.contains("default-features = false"))
        );
        let check = |text: &str, path: &Path| {
            let words = text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'));
            for word in words {
                assert!(
                    !names.iter().any(|name| name == word),
                    "direct page engine dependency {word} in {}",
                    path.display()
                );
                assert!(
                    !word.starts_with(concat!("evaluate", "_script")),
                    "script evaluation in {}",
                    path.display()
                );
            }
        };
        check(&manifest, Path::new("Cargo.toml"));
        let mut dirs = vec![root.join("src")];
        let mut measurements = 0;
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    let text = read(&path);
                    check(&text, &path);
                    let calls = text
                        .matches(concat!("alfonso_page_view::", "measure("))
                        .count();
                    if calls != 0 {
                        assert!(path.ends_with("panes/document/native_page.rs"));
                        measurements += calls;
                    }
                }
            }
        }
        assert_eq!(
            measurements, 1,
            "only the built-in probe may measure the page"
        );
    }
}
