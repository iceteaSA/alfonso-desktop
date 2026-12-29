//! Adapts Rune's physical window geometry to the shared placement rules.

use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use alfonso_core::panes::rail::RailList;
use alfonso_core::placement::{
    self, Saved, SavedBounds, WindowRecord, WindowRecords, WindowRegistry,
};
use alfonso_core::views::WindowChoices;
use rune::{
    Display, NativeDisplayId, SharedWindowSpec, WindowHandle, WindowOptions, WindowPlacement,
    WindowSpec,
};

use crate::module_health::recovery::reopen;
use crate::snapshot_writer::AT_QUIT;
use crate::state::App;
use crate::state::window::{MAIN, shared_key};

pub(crate) mod last_step;

type PhysicalRect = ((i32, i32), (u32, u32));

// Rune gives no display identity that survives a restart. The saved position is
// in desktop pixels and is used only if the same rectangle and scale are still
// there, whichever monitor occupies them. Unlike a reused display id, this
// cannot send the window to a different rectangle.
fn display_name(((x, y), (width, height)): PhysicalRect, scale: f64) -> String {
    format!("{x},{y} {width}x{height} @{scale}")
}

/// A display's fixed desktop origin and the scale of distances from it.
#[derive(Clone, Copy)]
struct DisplayUnits {
    origin: (i32, i32),
    scale: f64,
}

impl DisplayUnits {
    fn new(display: &Display) -> Self {
        Self {
            origin: display.position,
            scale: display.scale,
        }
    }

    fn points(self, bounds: SavedBounds) -> SavedBounds {
        let points = |physical| (f64::from(physical) / self.scale) as f32;
        SavedBounds {
            x: points(bounds.x - self.origin.0 as f32),
            y: points(bounds.y - self.origin.1 as f32),
            width: points(bounds.width),
            height: points(bounds.height),
        }
    }

    fn pixels(self, bounds: SavedBounds) -> PhysicalRect {
        let pixels = |points| (f64::from(points) * self.scale).round();
        (
            (
                self.origin.0 + pixels(bounds.x) as i32,
                self.origin.1 + pixels(bounds.y) as i32,
            ),
            (pixels(bounds.width) as u32, pixels(bounds.height) as u32),
        )
    }
}

fn physical_bounds(((x, y), (width, height)): PhysicalRect) -> SavedBounds {
    SavedBounds {
        x: x as f32,
        y: y as f32,
        width: width as f32,
        height: height as f32,
    }
}

/// Where and how one window opens.
pub(crate) struct Opening {
    options: WindowOptions,
    maximized: bool,
    /// The display the window opens on, and its scale, when the app places
    /// the window itself.
    display: Option<(PhysicalRect, f64)>,
}

impl Opening {
    /// Opens where the system puts a new window, at the default size.
    pub(crate) fn anywhere() -> Self {
        Self {
            options: WindowOptions::default(),
            maximized: false,
            display: None,
        }
    }

    /// Gives a window that shares the app's state this place. On macOS no
    /// click that only brings the window forward reaches a control, as in
    /// the main window. Rune has no maximized switch for such a window, so
    /// a maximized one opens from a whole placement, which also says the
    /// bounds it is restored to.
    pub(crate) fn apply(self, spec: SharedWindowSpec<App>) -> SharedWindowSpec<App> {
        let options = self.options;
        let (position, size) = (options.position, options.physical_size);
        let spec = spec.options(options.macos(|mac| mac.accepts_first_mouse(false)));
        match (self.maximized, self.display, position, size) {
            (true, Some((display, scale)), Some(position), Some(size)) => {
                spec.window_placement(WindowPlacement {
                    position,
                    content_position: position,
                    content_size: size,
                    display: Some(display),
                    scale,
                    maximized: true,
                    restore: Some((position, size)),
                    ..Default::default()
                })
            }
            _ => spec,
        }
    }

    /// Shows a hidden window here, restored and in front with the keyboard,
    /// as a new window opens. Where the system places windows it shows where
    /// it was.
    pub(crate) fn show(self, window: &WindowHandle) {
        if let (Some(position), Some(size), Some((_, scale))) = (
            self.options.position,
            self.options.physical_size,
            self.display,
        ) {
            let points = |pixels: u32| (f64::from(pixels) / scale) as f32;
            window.set_position(position);
            window.resize_instant((points(size.0), points(size.1)));
        }
        window.open();
    }
}

/// Where a window may open on `display`: the whole display on macOS and
/// Linux, the display without the taskbar on Windows (`work_area`). Rune can
/// also give the area without the Dock, the menu bar and X11 panels, but
/// windows saved on those systems were placed against the whole display, so
/// switching would move where they reopen.
fn visible(display: &Display, work_area: bool) -> PhysicalRect {
    if work_area {
        display.work_area()
    } else {
        (display.position, display.size)
    }
}

/// Where a new window opens beside `opener`, a window placed on a display
/// whose `room` is where windows may open on it ([`visible`]): moved down
/// and right from it at its size, kept inside that room
/// (`placement::next_to`). An opener that cannot be measured, or is
/// minimized or full screen, leaves the new window to the system, at the
/// default size.
fn beside(opener: Option<WindowPlacement>, on: Option<(&Display, PhysicalRect)>) -> Opening {
    let place = opener.and_then(here);
    let (Some((display, room)), Some(bounds)) = (on, place.and_then(|place| place.bounds)) else {
        return Opening::anywhere();
    };
    let units = DisplayUnits::new(display);
    let room = units.points(physical_bounds(room));
    let at = placement::next_to(units.points(bounds), Some(room));
    let (position, size) = units.pixels(at);
    Opening {
        options: WindowOptions::default()
            .position(position)
            .physical_size(size),
        maximized: false,
        display: Some(((display.position, display.size), display.scale)),
    }
}

/// Where a window opens on the connected displays: at its saved place when
/// `record` has one that still fits, else centred on the primary display at
/// the default size. On Wayland the compositor places it.
fn opening(record: Option<&WindowRecord>, displays: &[Display], view_only: bool) -> Opening {
    let displays_in_points: Vec<_> = displays
        .iter()
        .map(|display| {
            let rect = (display.position, display.size);
            let units = DisplayUnits::new(display);
            let visible = visible(display, cfg!(windows));
            placement::Display {
                name: display_name(rect, display.scale),
                bounds: units.points(physical_bounds(rect)),
                visible_bounds: units.points(physical_bounds(visible)),
            }
        })
        .collect();
    let primary = displays.iter().position(|display| display.primary);
    let mut place = record
        .and_then(|record| record.place.clone())
        .filter(|_| !view_only);
    if let Some(place) = place.as_mut()
        && let Some(at) = displays_in_points
            .iter()
            .position(|display| display.name.eq_ignore_ascii_case(&place.display))
    {
        let units = DisplayUnits::new(&displays[at]);
        place.bounds = place.bounds.map(|bounds| units.points(bounds));
    }
    let opening = WindowRecord {
        place,
        ..WindowRecord::default()
    }
    .opening(
        &displays_in_points,
        primary.map(|at| displays_in_points[at].visible_bounds),
    );
    let mut options = WindowOptions::default();
    let mut display = None;
    // Wayland places the window itself; the app's logical default lets it size
    // the content at the scale of whichever output the compositor chooses.
    if !view_only && let Some(at) = opening.display.or(primary) {
        let (position, size) = DisplayUnits::new(&displays[at]).pixels(opening.bounds);
        options.position = Some(position);
        options.physical_size = Some(size);
        display = Some((
            (displays[at].position, displays[at].size),
            displays[at].scale,
        ));
    }
    Opening {
        options,
        maximized: opening.maximized,
        display,
    }
}

fn here(window: WindowPlacement) -> Option<Saved> {
    // Rune cannot give the windowed bounds while full screen. An iconified
    // window may also have moved without the person choosing a new place.
    if window.minimized || window.full_screen {
        return None;
    }
    Some(Saved {
        display: display_name(window.display?, window.scale),
        bounds: Some(physical_bounds(
            window
                .restore
                .unwrap_or((window.position, window.content_size)),
        )),
        maximized: window.maximized,
    })
}

/// The points at which the open windows' records are saved while the app
/// runs. A window's close and the app's quit save through their own hooks.
#[derive(Clone, Copy)]
pub(crate) enum Save {
    /// A frame: each window whose page, picks, tabs, Alfonso, rail, rail
    /// line or workspace changed saves its record, with the place it has
    /// now.
    View,
    /// The minute tick: every window saves, with the place it has now.
    Minute,
}

/// What a window shows now, as its saved record keeps it.
pub(crate) struct Showing<'a> {
    pub(crate) page: &'a str,
    pub(crate) choices: &'a WindowChoices,
    /// The Alfonso it follows, or nothing.
    pub(crate) focus: &'a str,
    pub(crate) rail_open: bool,
    /// The place rows its rail's line stands at; none where every place
    /// fits.
    pub(crate) rail_place_rows: Option<u32>,
    /// What its rail lists, and in what order.
    pub(crate) rail_list: &'a RailList,
}

impl Showing<'_> {
    /// Whether `record` already holds this, leaving its place aside.
    fn held_by(&self, record: &WindowRecord) -> bool {
        record.page == self.page
            && record.choices == *self.choices
            && record.focus.as_deref() == Some(self.focus)
            && record.rail_open == Some(self.rail_open)
            && record.rail_place_rows == Some(self.rail_place_rows)
            && record.rail_list.as_ref() == Some(self.rail_list)
    }

    /// A record of this, at `place`. Every value is written out, so the
    /// record no longer takes the views file's when it reopens.
    pub(crate) fn record(&self, place: Option<Saved>) -> WindowRecord {
        WindowRecord {
            page: self.page.to_owned(),
            place,
            choices: self.choices.clone(),
            focus: Some(self.focus.to_owned()),
            rail_open: Some(self.rail_open),
            scope: None,
            rail_list: Some(self.rail_list.clone()),
            rail_place_rows: Some(self.rail_place_rows),
        }
    }
}

/// `now` as the window has to be asked for to stand there again, where the
/// window manager puts the content, not the frame, at the place asked for.
fn by_content(mut now: WindowPlacement) -> WindowPlacement {
    let frame = (
        now.content_position.0 - now.position.0,
        now.content_position.1 - now.position.1,
    );
    if let Some((position, _)) = &mut now.restore {
        *position = (position.0 + frame.0, position.1 + frame.1);
    }
    now.position = now.content_position;
    now
}

/// Where a window's native handle goes once Rune has made the window.
type Handle = Rc<RefCell<Option<WindowHandle>>>;

/// An open window's native handle, by the number the window file knows the
/// window by.
struct Native {
    number: u64,
    handle: Handle,
    /// Where the start asked for the window, until it was seen to have moved.
    asked: Option<(i32, i32)>,
    /// Its close already saved it: the hooks that follow neither measure
    /// it again nor change its record.
    flushed: bool,
}

/// The window file: every open window's record, in the order the windows
/// were registered, and the last snapshot submitted. Each window updates only
/// its own record, and every write publishes all of them at once.
#[derive(Default)]
pub(crate) struct WindowFile {
    dir: Option<PathBuf>,
    /// Whether this run may write the file. A run that only looks, or one
    /// that draws pictures (`--alone`, `--pane`), never does.
    writes: bool,
    view_only: bool,
    /// The saved records this run opens, in record order, until the app's
    /// construction registers their windows.
    opening: Vec<WindowRecord>,
    /// Saved records whose windows this run does not open. Each write puts
    /// them back as they were read, after the open windows' records, so
    /// none is lost.
    held: Vec<WindowRecord>,
    /// The handle of each window the start opens, in record order, until
    /// the window is registered.
    slots: Vec<Handle>,
    /// Where the start asks for each of them, on the whole desktop.
    asked: Vec<Option<(i32, i32)>>,
    /// Whether the window manager puts a new window's content at the place the
    /// window was asked for, as Openbox does, and its title bar above that. The
    /// frame's place, asked for at each start, would then take the window
    /// higher every time, until its title bar is off the screen.
    by_content: bool,
    /// Every open window's record, by window number, in registration order.
    registry: WindowRegistry,
    natives: Vec<Native>,
    /// What was read at start, then the last complete snapshot submitted.
    saved: Option<Arc<WindowRecords>>,
    writer: crate::snapshot_writer::Writes,
    /// The app is quitting: a window that closes from now on keeps its
    /// record.
    quitting: bool,
    /// Where the main window's native handle goes. Rune keeps the main window
    /// when it closes while another stays open, and shows it again when the
    /// person opens a window then.
    main: Handle,
    /// Set by each wake from the app's own threads, until a poll takes it.
    woken: Arc<AtomicBool>,
    /// The system title each open window was last given, by window number.
    titles: HashMap<u64, String>,
    /// Whether a window this run opens was saved on the Runs place earlier
    /// builds had, which now opens Analytics on its Runs tab.
    opens_runs_place: bool,
    /// The press that quits this copy to open the installed one.
    pub(crate) reopening: reopen::Reopening,
    /// Since when Subconscious has recognised this copy.
    pub(crate) restarted: crate::module_health::recovery::restarted::Clock,
    /// What the app does once it has quit.
    pub(crate) last_step: last_step::LastStep,
}

impl WindowFile {
    /// The first open window, used to parent system prompts on Windows.
    #[cfg(windows)]
    pub(crate) fn native_window(&self) -> Option<WindowHandle> {
        let first = self.registry.first()?;
        self.native(first)?.handle.borrow().clone()
    }

    /// The main window's native handle, open or hidden; none in a run
    /// without real windows.
    pub(crate) fn main_window(&self) -> Option<WindowHandle> {
        self.main.borrow().clone()
    }

    /// The native handle of the open window numbered `number`; none in a
    /// run without real windows.
    pub(crate) fn window_handle(&self, number: u64) -> Option<WindowHandle> {
        self.native(number)?.handle.borrow().clone()
    }

    /// Where a window opens beside the open window numbered `number`. On
    /// Wayland the compositor places it.
    pub(crate) fn beside(&self, number: u64) -> Opening {
        let opener = self
            .native(number)
            .and_then(|native| native.handle.borrow().clone());
        match opener {
            Some(opener) if !self.view_only => {
                let display = opener.display();
                let on = display
                    .as_ref()
                    .map(|display| (display, visible(display, cfg!(windows))));
                beside(opener.placement(), on)
            }
            _ => Opening::anywhere(),
        }
    }

    /// What the app's waker sets on each wake, for the waker to hold.
    pub(crate) fn wake_flag(&self) -> Arc<AtomicBool> {
        self.woken.clone()
    }

    /// Whether the app's own threads woke the app since this was last asked.
    pub(crate) fn take_wake(&self) -> bool {
        self.woken.swap(false, Ordering::AcqRel)
    }

    /// The system title window `number` was last given.
    pub(crate) fn title(&self, number: u64) -> Option<&str> {
        self.titles.get(&number).map(String::as_str)
    }

    /// Notes the system title window `number` is given now.
    pub(crate) fn retitle(&mut self, number: u64, title: String) {
        self.titles.insert(number, title);
    }

    pub(crate) fn uses_wayland(&self) -> bool {
        self.view_only
    }

    /// Reads the saved records, unless the run only looks. Of those, the run
    /// opens the first alone, or every one when
    /// [`OPENS_EVERY_RECORD`](crate::windows::OPENS_EVERY_RECORD) says so;
    /// a picture run always opens the first alone and writes nothing.
    pub(crate) fn open(
        config: Option<&Path>,
        looks_only: bool,
        pictures: bool,
        report: impl FnOnce(&str),
    ) -> Self {
        let dir = config.map(Path::to_path_buf);
        let saved = if looks_only {
            WindowRecords::default()
        } else {
            WindowRecords::read(dir.as_deref(), report)
        };
        let mut opening = saved.windows.clone();
        // A window saved on the Runs place opens Analytics. What the file
        // holds stays as read, so the next save writes the moved records.
        let moved: Vec<bool> = opening
            .iter_mut()
            .map(|record| alfonso_core::views::move_off_runs_place(&mut record.page))
            .collect();
        let opens = if pictures || !crate::windows::OPENS_EVERY_RECORD {
            1
        } else {
            opening.len()
        };
        let held = opening.split_off(opens.min(opening.len()));
        Self {
            dir,
            writes: !looks_only && !pictures,
            opening,
            held,
            saved: Some(Arc::new(saved)),
            opens_runs_place: moved.into_iter().take(opens).any(|moved| moved),
            ..Self::default()
        }
    }

    /// Whether a window this run opens was saved on the Runs place earlier
    /// builds had, so Analytics opens on its Runs tab, which shows what
    /// that place did.
    pub(crate) fn opens_runs_place(&self) -> bool {
        self.opens_runs_place
    }

    /// A file that opens `records`, every one, and writes to `config` when
    /// it is given: a test's start once the file has been chosen.
    #[cfg(test)]
    pub(crate) fn chosen(config: Option<&Path>, records: Vec<WindowRecord>) -> Self {
        Self {
            dir: config.map(Path::to_path_buf),
            writes: config.is_some(),
            opening: records,
            ..Self::default()
        }
    }

    /// The records a start opens, in record order, for the app's
    /// construction to register.
    pub(crate) fn take_opening(&mut self) -> Vec<WindowRecord> {
        std::mem::take(&mut self.opening)
    }

    /// The handles of the windows the start opens, the first window's
    /// first, made before any is registered.
    fn slots(&mut self) -> Vec<Handle> {
        let windows = self.opening.len().max(1);
        self.slots.resize_with(windows, Handle::default);
        self.slots.clone()
    }

    /// Starts keeping the record of the window numbered `number`, after
    /// every open window's. Returns where its native handle goes.
    pub(crate) fn register(&mut self, number: u64, record: WindowRecord) -> Handle {
        let handle = if self.slots.is_empty() {
            Handle::default()
        } else {
            self.slots.remove(0)
        };
        let asked = if self.asked.is_empty() {
            None
        } else {
            self.asked.remove(0)
        };
        if self.registry.register(number, record) {
            self.natives.push(Native {
                number,
                handle: handle.clone(),
                asked,
                flushed: false,
            });
        }
        handle
    }

    /// Starts keeping the record of a window the person opened while the
    /// app runs, as [`Self::register`] does, and writes the file with it at
    /// once, so a kill straight after still reopens it.
    pub(crate) fn opened(&mut self, number: u64, record: WindowRecord) -> Handle {
        let handle = self.register(number, record);
        self.publish(write);
        handle
    }

    /// Notes that the window numbered `number` gained the keyboard.
    pub(crate) fn focused(&mut self, number: u64) {
        self.registry.focused(number);
    }

    /// The open window that most recently gained the keyboard.
    pub(crate) fn last_used(&self) -> Option<u64> {
        self.registry.last_used()
    }

    fn native(&self, number: u64) -> Option<&Native> {
        self.natives.iter().find(|native| native.number == number)
    }

    fn flushed(&self, number: u64) -> bool {
        self.native(number).is_none_or(|native| native.flushed)
    }

    fn flush(&mut self, number: u64) {
        if let Some(native) = self
            .natives
            .iter_mut()
            .find(|native| native.number == number)
        {
            native.flushed = true;
        }
    }

    /// Whether `save` has anything to do for `event` while the open windows
    /// show `windows`.
    pub(crate) fn has_work<'a>(
        &self,
        windows: impl IntoIterator<Item = (u64, Showing<'a>)>,
        event: Save,
    ) -> bool {
        self.writes
            && self.dir.is_some()
            && windows
                .into_iter()
                .any(|(number, showing)| self.due(number, &showing, event))
    }

    fn due(&self, number: u64, showing: &Showing, event: Save) -> bool {
        !self.flushed(number)
            && self
                .registry
                .record(number)
                .is_some_and(|record| matches!(event, Save::Minute) || !showing.held_by(record))
    }

    pub(crate) fn save<'a>(
        &mut self,
        windows: impl IntoIterator<Item = (u64, Showing<'a>)>,
        event: Save,
    ) {
        self.save_with(windows, event, measure, write);
    }

    fn save_with<'a>(
        &mut self,
        windows: impl IntoIterator<Item = (u64, Showing<'a>)>,
        event: Save,
        measure: impl Fn(&RefCell<Option<WindowHandle>>) -> Option<WindowPlacement>,
        write: impl FnOnce(&Path, &WindowRecords) -> std::io::Result<()> + Send + 'static,
    ) {
        if !self.writes {
            return;
        }
        let mut stored = false;
        for (number, showing) in windows {
            if self.due(number, &showing, event) {
                self.store(number, &showing, &measure);
                stored = true;
            }
        }
        if stored && let Some(next) = self.snapshot() {
            let Some(dir) = self.dir.clone() else { return };
            let held = next.clone();
            match self.writer.queue(move || publish(&dir, &held, write)) {
                Ok(()) => self.saved = Some(next),
                Err(error) => {
                    self.saved = None;
                    alfonso_core::log_line!("could not start saving the windows: {error}");
                }
            }
        }
    }

    /// Puts what window `number` shows into its record, with the place it
    /// has now. A run that writes nothing measures nothing either.
    fn store(
        &mut self,
        number: u64,
        showing: &Showing,
        measure: &impl Fn(&RefCell<Option<WindowHandle>>) -> Option<WindowPlacement>,
    ) {
        if !self.writes {
            return;
        }
        let Some(native) = self.native(number) else {
            return;
        };
        let now = if self.view_only {
            None
        } else {
            measure(&native.handle)
        };
        if let Some(now) = &now {
            self.compare(number, now);
        }
        let by_content = self.by_content;
        let Some(held) = self.registry.record(number) else {
            return;
        };
        let place = if self.view_only {
            None
        } else {
            let now = now.map(|now| {
                if by_content {
                    self::by_content(now)
                } else {
                    now
                }
            });
            now.and_then(here).or_else(|| {
                // The window could not be measured just now. That is not a
                // move, so the place this window saved before stays.
                held.place.clone()
            })
        };
        let record = showing.record(place);
        self.registry.update(number, record);
    }

    /// Learns from window `number`, which stands `now`, where the window
    /// manager puts a window that was asked for at a place. A frame that isn't
    /// there yet says nothing, and neither does a window that fills its screen.
    fn compare(&mut self, number: u64, now: &WindowPlacement) {
        if now.maximized || now.minimized || now.full_screen {
            return;
        }
        let native = self.natives.iter_mut().find(|one| one.number == number);
        let Some(native) = native else { return };
        let Some(asked) = native.asked.filter(|asked| *asked != now.position) else {
            return;
        };
        self.by_content |= asked == now.content_position;
        native.asked = None;
    }

    fn snapshot(&self) -> Option<Arc<WindowRecords>> {
        if !self.writes || self.dir.is_none() {
            return None;
        }
        let mut next = self.registry.saved();
        next.windows.extend(self.held.iter().cloned());
        (self.saved.as_deref() != Some(&next) || self.writer.failed()).then(|| Arc::new(next))
    }

    pub(crate) fn finish_writes(&mut self) {
        if !self.writer.finish() {
            // A failed snapshot can be retried even if the choices didn't change.
            self.saved = None;
        }
    }

    /// Opening, closing and quitting are persistence boundaries: finish the
    /// previous write first, even if the final measurement hasn't changed.
    fn publish(&mut self, write: impl FnOnce(&Path, &WindowRecords) -> std::io::Result<()>) {
        self.finish_writes();
        if let (Some(dir), Some(next)) = (&self.dir, self.snapshot())
            && publish(dir, &next, write)
        {
            self.saved = Some(next);
        }
    }

    /// Window `number`'s close was asked for while its bounds are live.
    /// When it is the last window, its record is saved now with that
    /// place, and the close and quit hooks that follow do not measure it
    /// again. Any other window's record goes when it closes.
    fn close_requested(
        &mut self,
        number: u64,
        showing: &Showing,
        measure: impl Fn(&RefCell<Option<WindowHandle>>) -> Option<WindowPlacement>,
        write: impl FnOnce(&Path, &WindowRecords) -> std::io::Result<()>,
    ) {
        if self.writes && self.registry.count() == 1 && !self.flushed(number) {
            self.store(number, showing, &measure);
            self.flush(number);
            self.publish(write);
        }
    }

    /// Window `number` closed. When the app goes on without it, its record
    /// goes and the others are written. When it was the last window, or
    /// the app is quitting, its record stays, with the place it had when
    /// its close was asked for or, failing that, now. Returns whether the
    /// app goes on without it.
    fn closed(
        &mut self,
        number: u64,
        showing: &Showing,
        quitting: bool,
        measure: impl Fn(&RefCell<Option<WindowHandle>>) -> Option<WindowPlacement>,
        write: impl FnOnce(&Path, &WindowRecords) -> std::io::Result<()>,
    ) -> bool {
        if self.native(number).is_none() {
            return false;
        }
        let alone = !(quitting || self.quitting) && self.registry.count() > 1;
        self.titles.remove(&number);
        if alone {
            self.registry.close(number);
            self.natives.retain(|native| native.number != number);
        } else if !self.flushed(number) {
            self.store(number, showing, &measure);
            self.flush(number);
        }
        self.publish(write);
        alone
    }

    /// The app is quitting: every open window keeps its record, with the
    /// place it has now unless its close already saved one, and a window
    /// that closes from now on keeps its record too.
    fn quit<'a>(
        &mut self,
        windows: impl IntoIterator<Item = (u64, Showing<'a>)>,
        measure: impl Fn(&RefCell<Option<WindowHandle>>) -> Option<WindowPlacement>,
        write: impl FnOnce(&Path, &WindowRecords) -> std::io::Result<()>,
    ) {
        self.quitting = true;
        for (number, showing) in windows {
            if !self.flushed(number) {
                self.store(number, &showing, &measure);
                self.flush(number);
            }
        }
        self.publish(write);
    }
}

fn publish(
    dir: &Path,
    records: &WindowRecords,
    write: impl FnOnce(&Path, &WindowRecords) -> std::io::Result<()>,
) -> bool {
    if let Err(error) = write(dir, records) {
        alfonso_core::log_line!(
            "could not save the windows to {}: {error}",
            dir.join(placement::FILE_NAME).display()
        );
        return false;
    }
    true
}

fn measure(handle: &RefCell<Option<WindowHandle>>) -> Option<WindowPlacement> {
    handle.borrow().as_ref().and_then(WindowHandle::placement)
}

fn write(dir: &Path, records: &WindowRecords) -> std::io::Result<()> {
    records.write(dir)
}

/// A real window gets a native handle even when it must ignore saved placement.
pub(crate) fn run(
    app: rune::App<App>,
    config: Option<&Path>,
    real_window: bool,
    looks_only: bool,
    probe: bool,
) {
    let pictures = crate::instance::Run::current().draws_pictures();
    let mut file = WindowFile::open(config, looks_only, pictures, |line| {
        alfonso_core::log_line!("{line}")
    });
    file.last_step = last_step::LastStep::of_process();
    if !real_window {
        app.init(move || App::opening(file)).run();
        return;
    }
    let windows = move |displays: &[rune::Display]| {
        file.view_only = displays
            .iter()
            .any(|d| matches!(d.native_id(), Some(NativeDisplayId::Wayland(_))));
        [WindowSpec::from_app(
            MAIN,
            start(app, file, displays, probe),
        )]
    };
    // A Linux system can lack a library that windows need. Rune would only
    // write that to the error output.
    #[cfg(target_os = "linux")]
    if let Err(error) = rune::try_run_windows_with(rune::RunOptions::default(), windows) {
        crate::linux_startup::exit_for_window_error(&error);
    }
    #[cfg(not(target_os = "linux"))]
    rune::run_windows(windows);
}

/// A run with real windows, once the window file has chosen the saved
/// records it opens. The first opens as the main window, and each after it
/// as a window sharing the app's state, in record order; the app's
/// construction registers them in that order. Those after the first open
/// without taking the keyboard, so the first keeps it, and no window is
/// raised.
///
/// The main window is kept when it closes (`keep_running`): Rune would
/// otherwise end the app with it, though other windows are open. It hides,
/// and the app quits itself when the last open window closes.
pub(crate) fn start(
    app: rune::App<App>,
    mut file: WindowFile,
    displays: &[Display],
    probe: bool,
) -> rune::App<App> {
    #[cfg(not(feature = "tooling"))]
    let _ = probe;
    let view_only = file.view_only;
    let slots = file.slots();
    file.main = slots[0].clone();
    let mut openings = file
        .opening
        .iter()
        .map(|record| opening(Some(record), displays, view_only))
        .collect::<Vec<_>>()
        .into_iter();
    let first = openings
        .next()
        .unwrap_or_else(|| opening(None, displays, view_only));
    file.asked = std::iter::once(&first)
        .chain(openings.as_slice())
        .map(|opening| opening.options.position)
        .collect();
    let first_slot = slots[0].clone();
    let mut app = app
        .init(move || {
            #[cfg_attr(not(feature = "tooling"), allow(unused_mut))]
            let mut s = App::opening(file);
            #[cfg(feature = "tooling")]
            if probe {
                // A start option belongs to the first window, which asked for it.
                let first = s.windows.first_id();
                crate::panes::document::native_page::probe(&mut s, first);
            }
            s
        })
        .on_window(move |window| *first_slot.borrow_mut() = Some(window.clone()))
        .keep_running()
        .on_close_request(close_requested)
        .on_quit_request_with_reason(quit_requested)
        .on_close(close_or_quit)
        .on_quit(quit)
        .maximized(first.maximized)
        .window_options(first.options);
    for (at, opening) in openings.enumerate() {
        let number = at as u64 + 2;
        let handle = app.shared_window(crate::windows::spec(shared_key(number), opening, true));
        *slots[at + 1].borrow_mut() = Some(handle);
    }
    app
}

/// The window key a hook runs in, kept apart from the `Tx` the hook passes on.
fn key_of(tx: &rune::Tx) -> Option<String> {
    tx.window_key().map(str::to_owned)
}

/// Runs when a window closes: by itself, as the last window, or because the
/// app quits. A window that closes while another stays open is forgotten
/// with its record. The last window, and every window that closes for a
/// quit, keeps its record, and the last window's close quits the app, as
/// Rune keeps the main window running when it closes. A quit is told from a
/// close by what Rune reports (`rune::quitting`), never by when windows
/// close.
pub(super) fn close_or_quit(s: &mut App, tx: &mut rune::Tx) {
    let key = key_of(tx);
    let key = key.as_deref();
    if !s.windows.has(key) {
        // It closed alone before; Rune can still run its hooks as the app quits.
        return;
    }
    // The person's words first, whatever becomes of the rest.
    keep_words(s, key);
    s.drafts.flush_pending(s.windows.get(key).gate.looks_only());
    s.flush_chat_moves(key);
    crate::panes::sign_ins::retire_window(s, tx);
    s.windows.get_mut(key).native_pages.close();
    let number = s.windows.number(key);
    let showing = crate::windows::showing(s.windows.get(key));
    if s.window_place
        .closed(number, &showing, rune::quitting(), measure, write)
    {
        forget_window(s, key);
    } else if !rune::quitting() && s.windows.iter().count() == 1 {
        crate::source::account_login::quitting(s);
        crate::source::connect_github::quitting(s);
        crate::source::phone_code::quitting(s);
        tx.quit();
    }
}

/// Puts the replies still being written in the window `which` with the
/// person's other drafts, before the window goes.
fn keep_words(s: &mut App, which: impl crate::state::Which) {
    use crate::panes::{document::notes, reader::drafts};
    notes::keep_replies(s, which, notes::Closing::Every);
    drafts::keep_replies(s, which);
}

/// A paired computer can ask this computer to confirm an approval after
/// the window closes. Its unanswered press still counts when matching the
/// request, but cannot open the confirmation in a different window.
pub(crate) fn forget_window(s: &mut App, key: Option<&str>) {
    let number = s.windows.number(key);
    crate::source::approval_key::presence_ui::window_closing(s, key);
    // Every paired computer's Permissions list it wanted is read no more for
    // it.
    let window = s.windows.id_of(key);
    s.data.withdraw_paired_permissions_in(window);
    crate::dialog::doctor::window_closing(s, window);
    s.windows.remove(key);
    s.settle_run_charts();
    // The code of a phone to add works no longer than its dialog is open,
    // and the remaining windows may be idle.
    crate::source::phone_code::settle(s);
    // Its Sessions list lets go of its computers now: another window's
    // frame may not come for a while.
    crate::source::quick_sessions::window_closed(s, number);
    // The remaining windows may be idle when the last chat in sight closes.
    s.poll_media_approvals();
    // Cancel this window's unsent review, not its draft or an Apply
    // already awaiting a reply.
    crate::source::settings_reads::Driver::window_closed(s, number);
}

/// Runs once when the app starts to quit, in the main window, before any
/// window closes for it: on macOS for ⌘Q, the app menu's Quit, the Dock's
/// Quit, and a logout, restart or shutdown; on Windows for a logoff or
/// shutdown. Every open window keeps its record, with the place it has now.
///
/// Rune runs it in the main window even when that one closed while another
/// stayed open. The key `tx` gives then names no open window, so what this
/// asks of a window it asks of one that is open. Saving comes before all
/// else: nothing that fails later may cost the person what they wrote.
pub(crate) fn quit(s: &mut App, tx: &mut rune::Tx) {
    for window in s.windows.ids() {
        keep_words(s, window);
    }
    let open = s.windows.first_id();
    s.drafts
        .flush_pending(s.windows.get(open).gate.looks_only());
    s.flush_chat_moves(open);
    let windows = s
        .windows
        .numbered()
        .map(|(number, window)| (number, crate::windows::showing(window)));
    s.window_place.quit(windows, measure, write);
    // The other files are written by threads of their own, which end with
    // the process.
    s.saves.wait(AT_QUIT);
    // Once everything is saved: a version that waits is put in place
    // as soon as this program has ended.
    crate::source::app_update::quitting(s);
    let key = key_of(tx);
    let key = key.as_deref();
    if s.windows.has(key) {
        crate::panes::sign_ins::retire_window(s, tx);
        s.windows.get_mut(key).native_pages.close();
    }
    crate::source::account_login::quitting(s);
    crate::source::connect_github::quitting(s);
    crate::source::phone_code::quitting(s);
    if reopen::quit_began(s) {
        end_live(s);
    }
}

/// Ends the calls and readers of the live connection, for a quit after which
/// this process goes on a little longer, while the installed copy already
/// starts. After any other quit the process ends at once, and they with it.
///
/// Nobody waits for them: one can be waiting for the person, in the system's
/// own question about a stored key. A write to the disk that has already
/// begun still finishes, and can do so beside the new copy without harm. The
/// account store is a database whose every write is one transaction under the
/// database's own lock, so it comes whole, before or after what the new copy
/// writes there. The other files are written beside their place and renamed
/// into it.
fn end_live(s: &mut App) {
    if let Some(live) = s.live.take() {
        last_step::drop_elsewhere(live, std::time::Duration::ZERO);
    }
}

pub(crate) fn close_requested(s: &mut App, tx: &mut rune::Tx) -> rune::CloseResponse {
    use crate::dialog::close_alfonso::{self, Request};

    if s.windows.iter().count() == 1
        && let Some(window) = s.windows.id(tx.window_key())
        && !rune::quitting()
        && !rune::session_ending()
        && close_alfonso::ask(s, window, Request::Close, tx)
    {
        return rune::CloseResponse::Defer;
    }
    prepare_close(s, tx);
    rune::CloseResponse::Close
}

fn quit_requested(s: &mut App, reason: rune::QuitReason, tx: &mut rune::Tx) -> rune::QuitResponse {
    use crate::dialog::close_alfonso::{self, Request};

    // Unknown can be an outside termination with no recognized reason.
    // Ask only for a known user request, so an OS exit never has to wait.
    if reason == rune::QuitReason::User
        && close_alfonso::ask(s, s.last_used_window(), Request::Quit, tx)
    {
        rune::QuitResponse::Defer
    } else {
        rune::QuitResponse::Quit
    }
}

pub(crate) fn close_anyway(s: &mut App, tx: &mut rune::Tx) {
    prepare_close(s, tx);
    tx.close_window();
}

fn prepare_close(s: &mut App, tx: &mut rune::Tx) {
    let key = key_of(tx);
    let key = key.as_deref();
    if s.windows.has(key) {
        // The request still has live, visible bounds; the later close and
        // quit hooks do not measure them again.
        crate::panes::sign_ins::leave(s, alfonso_core::sign_ins::state::Close::Window, tx);
        s.windows.get_mut(key).native_pages.close();
        let number = s.windows.number(key);
        let showing = crate::windows::showing(s.windows.get(key));
        s.window_place
            .close_requested(number, &showing, measure, write);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use alfonso_core::panes::rail::{Choice, Sort};
    use alfonso_core::views::{Component, Pages};
    use alfonso_core::wire::fleet::Fleet;

    use super::*;

    fn displays() -> [Display; 2] {
        [
            Display {
                id: None,
                name: Some("Primary".into()),
                position: (0, 0),
                size: (1920, 1080),
                scale: 1.,
                primary: true,
            },
            Display {
                id: None,
                name: Some("External".into()),
                position: (-3200, -120),
                size: (3200, 2000),
                scale: 2.,
                primary: false,
            },
        ]
    }

    fn window(
        display: &Display,
        position: (i32, i32),
        content_size: (u32, u32),
    ) -> WindowPlacement {
        WindowPlacement {
            position,
            content_position: (position.0 + 8, position.1 + 30),
            content_size,
            display: Some((display.position, display.size)),
            scale: display.scale,
            ..Default::default()
        }
    }

    fn record(place: Option<Saved>, page: &str) -> WindowRecord {
        WindowRecord {
            page: page.into(),
            place,
            ..WindowRecord::default()
        }
    }

    /// What a test window shows.
    struct Shows {
        page: String,
        choices: WindowChoices,
        focus: String,
        rail_open: bool,
        rail_list: RailList,
    }

    impl Shows {
        fn new(page: &str, focus: &str) -> Self {
            Self {
                page: page.into(),
                choices: WindowChoices::default(),
                focus: focus.into(),
                rail_open: true,
                rail_list: RailList::default(),
            }
        }

        fn showing(&self) -> Showing<'_> {
            Showing {
                page: &self.page,
                choices: &self.choices,
                focus: &self.focus,
                rail_open: self.rail_open,
                rail_place_rows: None,
                rail_list: &self.rail_list,
            }
        }

        fn at(&self, place: Option<Saved>) -> WindowRecord {
            self.showing().record(place)
        }
    }

    fn both<'a>(a: &'a Shows, b: &'a Shows) -> [(u64, Showing<'a>); 2] {
        [(1, a.showing()), (2, b.showing())]
    }

    struct Config(PathBuf);

    impl Config {
        fn new(test: &str) -> Self {
            Self(std::env::temp_dir().join(format!("alfonso-window-{}-{test}", std::process::id())))
        }

        fn holding(test: &str, records: Vec<WindowRecord>) -> Self {
            let dir = Self::new(test);
            WindowRecords { windows: records }.write(&dir.0).unwrap();
            dir
        }

        fn open(&self, looks_only: bool, pictures: bool) -> WindowFile {
            WindowFile::open(Some(&self.0), looks_only, pictures, |line| panic!("{line}"))
        }

        fn read(&self) -> WindowRecords {
            WindowRecords::read(Some(&self.0), |line| panic!("{line}"))
        }

        fn bytes(&self) -> Vec<u8> {
            std::fs::read(self.0.join(placement::FILE_NAME)).unwrap()
        }
    }

    impl Drop for Config {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Measures only the window whose handle is `which`, at `sample`;
    /// measuring any other window fails the test.
    fn only(
        which: &Handle,
        sample: Option<WindowPlacement>,
    ) -> impl Fn(&RefCell<Option<WindowHandle>>) -> Option<WindowPlacement> + '_ {
        move |cell: &RefCell<Option<WindowHandle>>| {
            assert!(std::ptr::eq(cell, &**which), "measured another window");
            sample
        }
    }

    fn unmeasured(_: &RefCell<Option<WindowHandle>>) -> Option<WindowPlacement> {
        panic!("measured a window")
    }

    fn unwritten(_: &Path, _: &WindowRecords) -> std::io::Result<()> {
        panic!("wrote the window file")
    }

    #[test]
    fn connected_displays_reopen_at_physical_position_and_size_at_scale_one_and_two() {
        let displays = displays();
        let examples = [
            ((120, 41), (1100, 704), "0,0 1920x1080 @1"),
            ((-3101, -67), (2301, 1441), "-3200,-120 3200x2000 @2"),
        ];
        for (display, (position, size, name)) in displays.iter().zip(examples) {
            let sample = window(display, position, size);
            let place = here(sample).unwrap();
            assert_eq!(place.display, name);
            assert_eq!(place.bounds, Some(physical_bounds((position, size))));
            let plan = opening(Some(&record(Some(place), "Fleet")), &displays, false);
            assert_eq!(
                plan.options.position,
                Some(position),
                "scale {}",
                display.scale
            );
            assert_eq!(
                plan.options.physical_size,
                Some(size),
                "scale {}",
                display.scale
            );
            assert!(!plan.maximized);
        }
    }

    #[test]
    fn oversized_and_undersized_windows_centre_on_their_display_but_missing_displays_use_primary() {
        let displays = displays();
        for size in [(3201, 1800), (1959, 1800)] {
            let place = here(window(&displays[1], (-3100, -70), size));
            let plan = opening(Some(&record(place, "Fleet")), &displays, false);
            assert_eq!(plan.options.position, Some((-2880, 60)));
            assert_eq!(plan.options.physical_size, Some((2560, 1640)));
        }
        let place = here(window(&displays[1], (-3100, -70), (2300, 1440)));
        let plan = opening(Some(&record(place, "Fleet")), &displays[..1], false);
        assert_eq!(plan.options.position, Some((320, 130)));
        assert_eq!(plan.options.physical_size, Some((1280, 820)));
    }

    #[test]
    fn a_saved_maximized_window_reopens_maximized_using_its_restore_bounds() {
        let displays = displays();
        let mut sample = window(&displays[0], (0, 0), (1920, 1080));
        sample.maximized = true;
        sample.restore = Some(((100, 40), (1300, 900)));
        let plan = opening(Some(&record(here(sample), "Fleet")), &displays, false);
        assert!(plan.maximized);
        assert_eq!(plan.options.position, Some((100, 40)));
        assert_eq!(plan.options.physical_size, Some((1300, 900)));
        assert_eq!(plan.display, Some((((0, 0), (1920, 1080)), 1.)));
    }

    #[test]
    fn each_record_opens_its_own_page_and_an_unknown_page_opens_the_first() {
        let pages = Pages::initial(None);
        let second = pages.views()[1].id.clone();
        let mut file = WindowFile::chosen(
            None,
            vec![record(None, &second), record(None, "not a page")],
        );
        let windows = crate::windows::restore(&mut file, &pages, &Fleet::default(), None, false);
        let shown: Vec<_> = windows
            .numbered()
            .map(|(number, window)| (number, window.pages.shown.clone()))
            .collect();
        assert_eq!(
            shown,
            [(1, second.clone()), (2, pages.views()[0].id.clone())]
        );
        assert_eq!(
            file.registry.saved().windows.len(),
            2,
            "both windows were registered with the file"
        );
        assert_eq!(
            file.last_used(),
            Some(1),
            "the first window holds the keyboard"
        );
    }

    #[test]
    fn a_switch_returns_before_the_window_write_and_quit_keeps_the_last_pick() {
        use std::{sync::mpsc, thread};

        let dir = Config::new("switch");
        let mut file = dir.open(false, false);
        let mut a = Shows::new("Focus", "first");
        let b = Shows::new("Fleet", "fixed");
        file.register(1, a.at(None));
        file.register(2, b.at(None));
        let window_thread = thread::current().id();
        let (entered, started) = mpsc::channel();
        let (release, wait) = mpsc::channel();
        a.focus = "second".into();
        file.save_with(
            both(&a, &b),
            Save::View,
            |_| None,
            move |dir, next| {
                assert_ne!(
                    thread::current().id(),
                    window_thread,
                    "switch did disk work on the window thread"
                );
                entered.send(()).unwrap();
                wait.recv_timeout(std::time::Duration::from_secs(10))
                    .unwrap();
                next.write(dir)
            },
        );
        started
            .recv_timeout(std::time::Duration::from_secs(10))
            .unwrap();
        // The disk has not answered yet. Two more picks must still fit, and
        // the complete latest snapshot supersedes the intermediate pick.
        a.focus = "third".into();
        file.save_with(both(&a, &b), Save::View, |_| None, unwritten);
        a.focus = "fourth".into();
        file.save(both(&a, &b), Save::View);
        assert!(!dir.0.join(placement::FILE_NAME).exists());
        release.send(()).unwrap();
        file.quit(both(&a, &b), |_| None, unwritten);
        assert_eq!(dir.read().windows, [a.at(None), b.at(None)]);
    }

    #[test]
    fn a_failed_pick_is_retried_on_quit_even_when_the_window_did_not_change() {
        let dir = Config::new("retry-pick");
        let mut file = dir.open(false, false);
        let mut a = Shows::new("Focus", "first");
        file.register(1, a.at(None));
        a.focus = "second".into();
        let (sent, received) = std::sync::mpsc::channel();
        file.save_with(
            [(1, a.showing())],
            Save::View,
            |_| None,
            move |_, _| {
                sent.send(()).unwrap();
                Err(std::io::ErrorKind::Interrupted.into())
            },
        );
        file.quit([(1, a.showing())], |_| None, write);
        received.try_recv().unwrap();
        assert_eq!(dir.read().windows, [a.at(None)]);
    }

    #[test]
    fn each_window_saves_its_own_record_on_change_and_on_the_minute() {
        let dir = Config::new("changes");
        let [display, _] = displays();
        let a_at = window(&display, (100, 100), (1300, 840));
        let b_at = window(&display, (400, 200), (1300, 840));
        let mut a = Shows::new("Fleet", "x");
        let mut b = Shows::new("Work", "x");
        let mut file = dir.open(false, false);
        let a_handle = file.register(1, a.at(here(a_at)));
        let b_handle = file.register(2, b.at(here(b_at)));
        let writes = Arc::new(AtomicUsize::new(0));
        let count = writes.clone();
        let write = move |dir: &Path, next: &WindowRecords| {
            count.fetch_add(1, Ordering::Relaxed);
            next.write(dir)
        };
        assert!(!file.has_work(both(&a, &b), Save::View));
        file.save_with(both(&a, &b), Save::View, unmeasured, write.clone());
        file.finish_writes();
        assert_eq!(
            writes.load(Ordering::Relaxed),
            0,
            "nothing changed and nothing was saved yet"
        );
        let measure = |cell: &RefCell<Option<WindowHandle>>| {
            Some(if std::ptr::eq(cell, &*a_handle) {
                a_at
            } else {
                b_at
            })
        };
        file.save_with(both(&a, &b), Save::Minute, measure, write.clone());
        file.finish_writes();
        assert_eq!(writes.load(Ordering::Relaxed), 1);
        assert_eq!(dir.read().windows, [a.at(here(a_at)), b.at(here(b_at))]);

        // A change of Alfonso alone in the second window saves its record,
        // measuring it and no other.
        b.focus = "y".into();
        assert!(file.has_work(both(&a, &b), Save::View));
        file.save_with(
            both(&a, &b),
            Save::View,
            only(&b_handle, Some(b_at)),
            write.clone(),
        );
        file.finish_writes();
        assert_eq!(writes.load(Ordering::Relaxed), 2);
        assert_eq!(dir.read().windows[1].focus.as_deref(), Some("y"));
        let changes: [fn(&mut Shows); 4] = [
            |b| b.rail_list.choices = vec![Choice::Workspace("home".into())],
            |b| b.rail_open = false,
            |b| {
                b.choices.for_page("Work").tabs.insert(4, Component::Work);
            },
            |b| b.page = "Fleet".into(),
        ];
        for change in changes {
            change(&mut b);
            file.save_with(
                both(&a, &b),
                Save::View,
                only(&b_handle, Some(b_at)),
                write.clone(),
            );
            file.finish_writes();
        }
        assert_eq!(
            writes.load(Ordering::Relaxed),
            6,
            "each change of a window's own choices saved"
        );
        assert_eq!(dir.read().windows, [a.at(here(a_at)), b.at(here(b_at))]);
        assert!(!file.has_work(both(&a, &b), Save::View));

        // The first window moves; the second cannot be measured just now and
        // keeps its own place, never the first window's.
        let a_moved = window(&display, (160, 120), (1300, 840));
        let measure = |cell: &RefCell<Option<WindowHandle>>| {
            std::ptr::eq(cell, &*a_handle).then_some(a_moved)
        };
        file.save_with(both(&a, &b), Save::Minute, measure, write.clone());
        file.finish_writes();
        assert_eq!(writes.load(Ordering::Relaxed), 7);
        assert_eq!(dir.read().windows, [a.at(here(a_moved)), b.at(here(b_at))]);
        a.page = "Focus".into();
        file.save_with(both(&a, &b), Save::View, only(&a_handle, None), write);
        file.finish_writes();
        assert_eq!(dir.read().windows[0], a.at(here(a_moved)));
    }

    /// Some window managers put the content where the window was asked for, and
    /// its title bar above that. Start after start the window then stands where
    /// the person left it, and doesn't climb by its title bar each time.
    #[test]
    fn a_window_stays_where_it_was_whatever_the_window_manager_places() {
        let [display, _] = displays();
        let frame = (8, 30);
        for by_content in [false, true] {
            let dir = Config::new("climb");
            let shows = Shows::new("Fleet", "x");
            let mut asked = (100, 100);
            let mut stood = Vec::new();
            for start in 0..4 {
                let mut file = dir.open(false, false);
                file.asked = vec![Some(asked)];
                file.register(1, shows.at(None));
                let at = match by_content {
                    true => (asked.0 - frame.0, asked.1 - frame.1),
                    false => asked,
                };
                // Before the window has its frame, both stand at one place.
                let mut bare = window(&display, asked, (1300, 840));
                bare.content_position = asked;
                let mut now = window(&display, at, (1300, 840));
                for seen in [bare, now] {
                    file.save_with([(1, shows.showing())], Save::Minute, |_| Some(seen), write);
                }
                stood.push(at);
                // The person moves it once.
                if start == 1 {
                    now = window(&display, (at.0 + 300, at.1 + 40), (1300, 840));
                    stood.push(now.position);
                }
                file.close_requested(1, &shows.showing(), |_| Some(now), write);
                let kept = dir.read().windows[0].place.clone();
                let plan = opening(
                    Some(&record(kept, "Fleet")),
                    std::slice::from_ref(&display),
                    false,
                );
                asked = plan.options.position.expect("a saved place");
            }
            let first = stood[0];
            let moved = (first.0 + 300, first.1 + 40);
            assert_eq!(
                stood,
                [first, first, moved, moved, moved],
                "by content: {by_content}"
            );
        }
    }

    #[test]
    fn a_window_closed_alone_loses_its_record_and_the_last_keeps_its_place() {
        let dir = Config::new("close");
        let [display, _] = displays();
        let start = window(&display, (100, 100), (1300, 840));
        let end = window(&display, (200, 100), (1300, 840));
        let (a, b) = (Shows::new("Fleet", "x"), Shows::new("Work", "y"));
        let mut file = dir.open(false, false);
        let a_handle = file.register(1, a.at(here(start)));
        file.register(2, b.at(here(start)));
        file.save_with(both(&a, &b), Save::Minute, |_| Some(start), write);
        file.finish_writes();
        assert_eq!(dir.read().windows.len(), 2);

        // Closing the second window leaves the first, which then is first.
        assert!(file.closed(2, &b.showing(), false, unmeasured, write));
        assert_eq!(dir.read().windows, [a.at(here(start))]);
        assert_eq!(file.registry.first(), Some(1));
        assert_eq!(file.last_used(), None);

        // The last window's close request saves the place it has then; its
        // close hook neither measures again nor forgets it.
        file.close_requested(1, &a.showing(), only(&a_handle, Some(end)), write);
        assert!(!file.closed(1, &a.showing(), false, unmeasured, unwritten));
        assert!(!file.closed(1, &a.showing(), true, unmeasured, unwritten));
        assert_eq!(dir.read().windows, [a.at(here(end))]);
    }

    #[test]
    fn a_quit_keeps_every_window_with_the_place_it_has_then() {
        let dir = Config::new("quit");
        let [display, external] = displays();
        let a_at = window(&display, (100, 100), (1300, 840));
        let b_at = window(&external, (-3000, -100), (2600, 1700));
        let (a, b) = (Shows::new("Fleet", "x"), Shows::new("Work", "y"));
        let mut file = dir.open(false, false);
        let a_handle = file.register(1, a.at(None));
        file.register(2, b.at(None));
        let measure = |cell: &RefCell<Option<WindowHandle>>| {
            Some(if std::ptr::eq(cell, &*a_handle) {
                a_at
            } else {
                b_at
            })
        };
        file.quit(both(&a, &b), measure, write);
        let kept = [a.at(here(a_at)), b.at(here(b_at))];
        assert_eq!(dir.read().windows, kept);
        // The windows then close for the quit, the second while Rune
        // reports the quit and the first after; neither record goes.
        assert!(!file.closed(2, &b.showing(), true, unmeasured, unwritten));
        assert!(!file.closed(1, &a.showing(), false, unmeasured, unwritten));
        assert_eq!(dir.read().windows, kept);
        // The next start reads both records back, in their order.
        let reopened = dir.open(false, false);
        let read: Vec<_> = reopened.opening.iter().chain(&reopened.held).collect();
        assert_eq!(read, kept.iter().collect::<Vec<_>>());
    }

    #[test]
    fn a_start_opens_every_record_or_writes_back_those_it_leaves_closed() {
        let mut kept = Shows::new("Work", "y").at(None);
        kept.choices.for_page("Work").picks.insert(1, "y".into());
        // A list other than the first window's reads back as it was saved.
        kept.rail_list = Some(RailList {
            sort: Sort::Name,
            choices: vec![Choice::Workspace("home".into())],
        });
        let dir = Config::holding("held", vec![record(None, "Fleet"), kept.clone()]);
        let mut file = dir.open(false, false);
        let opening = file.take_opening();
        if crate::windows::OPENS_EVERY_RECORD {
            // Every window opens again, in the order the file keeps them.
            assert_eq!(opening, [record(None, "Fleet"), kept]);
            return;
        }
        assert_eq!(opening, [record(None, "Fleet")]);
        let mut a = Shows::new("Fleet", "x");
        file.register(1, a.at(None));
        a.page = "Focus".into();
        file.save_with([(1, a.showing())], Save::View, |_| None, write);
        file.finish_writes();
        assert_eq!(dir.read().windows, [a.at(None), kept]);
    }

    #[test]
    fn a_kill_after_a_save_restores_both_windows_never_one() {
        let dir = Config::new("kill");
        let [display, _] = displays();
        let at = window(&display, (100, 100), (1300, 840));
        let (a, b) = (Shows::new("Fleet", "x"), Shows::new("Work", "y"));
        let mut file = dir.open(false, false);
        file.register(1, a.at(None));
        file.register(2, b.at(None));
        file.save_with(both(&a, &b), Save::Minute, |_| Some(at), write);
        file.finish_writes();
        // Killed: no close or quit hook runs.
        drop(file);
        let restarted = dir.open(false, false);
        let read: Vec<_> = restarted.opening.iter().chain(&restarted.held).collect();
        assert_eq!(read, [&a.at(here(at)), &b.at(here(at))]);
    }

    #[test]
    fn a_picture_run_opens_the_first_record_alone_and_writes_nothing() {
        let dir = Config::holding(
            "pictures",
            vec![record(None, "Fleet"), record(None, "Work")],
        );
        let before = dir.bytes();
        let mut file = dir.open(false, true);
        assert_eq!(file.take_opening(), [record(None, "Fleet")]);
        let mut a = Shows::new("Fleet", "x");
        file.register(1, a.at(None));
        a.page = "Focus".into();
        assert!(!file.has_work([(1, a.showing())], Save::Minute));
        file.save_with([(1, a.showing())], Save::Minute, unmeasured, unwritten);
        file.close_requested(1, &a.showing(), unmeasured, unwritten);
        file.closed(1, &a.showing(), false, unmeasured, unwritten);
        file.quit([(1, a.showing())], unmeasured, unwritten);
        assert_eq!(dir.bytes(), before);
    }

    #[test]
    fn a_scripted_window_reads_no_place_and_writes_nothing() {
        let dir = Config::new("scripted");
        let path = dir.0.join(placement::FILE_NAME);
        std::fs::create_dir_all(&dir.0).unwrap();
        std::fs::write(&path, "not a window file").unwrap();
        let mut file = WindowFile::open(Some(&dir.0), true, false, |line| {
            panic!("script read a file: {line}")
        });
        assert!(file.take_opening().is_empty());
        let a = Shows::new("Work", "x");
        file.register(1, a.at(None));
        file.save_with(
            [(1, a.showing())],
            Save::Minute,
            |_| None,
            |dir, next| next.write(dir),
        );
        file.quit([(1, a.showing())], |_| None, |dir, next| next.write(dir));
        assert_eq!(std::fs::read_to_string(path).unwrap(), "not a window file");
    }

    #[test]
    fn a_real_review_window_neither_reads_nor_writes_its_place() {
        let run = crate::instance::Run::classify(false, false, false, false, true);
        let dir = Config::new("review");
        let path = dir.0.join(placement::FILE_NAME);
        std::fs::create_dir_all(&dir.0).unwrap();
        std::fs::write(&path, "not a window file").unwrap();
        let mut file = WindowFile::open(Some(&dir.0), run.looks_only(), false, |line| {
            panic!("the review window read a saved place: {line}")
        });
        assert!(run.has_real_window());
        let a = Shows::new("Work", "x");
        file.register(1, a.at(None));
        file.close_requested(1, &a.showing(), |_| None, |dir, next| next.write(dir));
        file.closed(
            1,
            &a.showing(),
            false,
            |_| None,
            |dir, next| next.write(dir),
        );
        assert_eq!(std::fs::read_to_string(path).unwrap(), "not a window file");
    }

    #[test]
    fn an_unreadable_window_file_logs_once_and_opens_like_no_file() {
        let dir = Config::new("unreadable");
        let mut missing = dir.open(false, false);
        assert!(missing.take_opening().is_empty());
        std::fs::create_dir_all(&dir.0).unwrap();
        std::fs::write(dir.0.join(placement::FILE_NAME), b"not a window file").unwrap();
        let mut lines = Vec::new();
        let mut unreadable = WindowFile::open(Some(&dir.0), false, false, |line| {
            lines.push(line.to_owned())
        });
        assert_eq!(lines.len(), 1);
        assert!(lines[0].starts_with("window.json could not be read"));
        assert!(unreadable.take_opening().is_empty());
        let displays = displays();
        let plan = opening(None, &displays, false);
        assert_eq!(plan.options.position, Some((320, 130)));
        assert_eq!(plan.options.physical_size, Some((1280, 820)));
        assert!(!plan.maximized);
    }

    #[test]
    fn wayland_keeps_everything_but_the_place() {
        let place = here(window(&displays()[0], (100, 100), (1300, 840)));
        let dir = Config::holding("wayland", vec![record(place.clone(), "Fleet")]);
        let plan = opening(Some(&record(place, "Fleet")), &displays(), true);
        assert_eq!(plan.options.position, None);
        assert_eq!(plan.options.physical_size, None);
        let mut file = dir.open(false, false);
        file.view_only = true;
        let opened = file.take_opening().remove(0);
        let mut a = Shows::new("Fleet", "x");
        a.choices.for_page("Fleet").picks.insert(1, "y".into());
        file.register(1, opened);
        file.save_with([(1, a.showing())], Save::Minute, unmeasured, write);
        file.finish_writes();
        assert_eq!(dir.read().windows, [a.at(None)]);
    }

    #[test]
    fn a_user_close_request_saves_the_page_and_allows_the_window_to_close() {
        let [display, _] = displays();
        let place = here(window(&display, (100, 100), (1300, 840)));
        let mut rt = crate::screen_tests::window();
        let page = rt.state.view().id.clone();
        let dir = Config::holding("user-close", vec![record(place.clone(), &page)]);
        rt.update(|s, tx| {
            *s = App::opening(dir.open(false, false));
            assert!(matches!(close_requested(s, tx), rune::CloseResponse::Close));
        });
        let saved = dir.read().windows;
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].page, page);
        assert_eq!(
            saved[0].place, place,
            "an unmeasured window keeps its place"
        );
    }

    /// A new window's physical position and size, and the display it opens
    /// on with that display's scale.
    type Beside = ((i32, i32), (u32, u32), Option<(PhysicalRect, f64)>);

    /// Where a window opens beside `opener` on `display`, whose room for
    /// windows is `room`, as physical position, size and display.
    fn opened_beside(opener: WindowPlacement, display: &Display, room: PhysicalRect) -> Beside {
        let opening = beside(Some(opener), Some((display, room)));
        assert!(!opening.maximized);
        (
            opening.options.position.expect("the app places it"),
            opening.options.physical_size.expect("at the opener's size"),
            opening.display,
        )
    }

    #[test]
    fn a_new_window_opens_down_and_right_of_its_opener_at_its_size_on_its_display_and_scale() {
        let [primary, external] = displays();
        let whole = |display: &Display| (display.position, display.size);
        assert_eq!(
            opened_beside(
                window(&primary, (100, 50), (1280, 820)),
                &primary,
                whole(&primary)
            ),
            ((128, 78), (1280, 820), Some((whole(&primary), 1.))),
        );
        // On the second display, at twice the scale, the step and the room
        // are in that display's points: 28 points are 56 pixels.
        assert_eq!(
            opened_beside(
                window(&external, (-3000, 0), (2560, 1640)),
                &external,
                whole(&external)
            ),
            ((-2944, 56), (2560, 1640), Some((whole(&external), 2.))),
        );
    }

    #[test]
    fn a_new_window_stays_inside_the_work_area_when_it_is_smaller_than_the_display() {
        let [primary, _] = displays();
        let opener = window(&primary, (600, 200), (1280, 820));
        // The whole display has room below the step; a taskbar 40 pixels
        // tall leaves the window pushed up to the work area's bottom.
        assert_eq!(
            opened_beside(opener, &primary, ((0, 0), (1920, 1080))).0,
            (628, 228)
        );
        assert_eq!(
            opened_beside(opener, &primary, ((0, 0), (1920, 1040))).0,
            (628, 220)
        );
    }

    #[test]
    fn an_opener_larger_than_the_room_puts_the_new_window_at_the_rooms_edge_on_that_axis_only() {
        let [primary, _] = displays();
        let room = ((0, 25), (1920, 1040));
        assert_eq!(
            opened_beside(window(&primary, (-10, -5), (2000, 1200)), &primary, room),
            ((0, 25), (2000, 1200), Some((((0, 0), (1920, 1080)), 1.))),
            "larger both ways: the room's top-left corner, at the opener's size"
        );
        assert_eq!(
            opened_beside(window(&primary, (100, 100), (2000, 820)), &primary, room).0,
            (0, 128),
            "wider only: the room's left edge, stepped down as usual"
        );
        assert_eq!(
            opened_beside(window(&primary, (100, 100), (1280, 1200)), &primary, room).0,
            (128, 25),
            "taller only: the room's top edge, stepped right as usual"
        );
    }

    #[test]
    fn an_opener_that_cannot_be_measured_leaves_the_new_window_to_the_system() {
        let [primary, _] = displays();
        let room = (primary.position, primary.size);
        let unplaced = |opening: Opening| {
            (
                opening.options.position,
                opening.options.physical_size,
                opening.display,
            )
        };
        assert_eq!(
            unplaced(beside(None, Some((&primary, room)))),
            (None, None, None)
        );
        let minimized = WindowPlacement {
            minimized: true,
            ..window(&primary, (100, 50), (1280, 820))
        };
        assert_eq!(
            unplaced(beside(Some(minimized), Some((&primary, room)))),
            (None, None, None)
        );
        assert_eq!(
            unplaced(beside(Some(window(&primary, (100, 50), (1280, 820))), None)),
            (None, None, None),
            "no display to measure it against"
        );
    }
}
