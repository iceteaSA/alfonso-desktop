//! Opens a step in a reader with its session's steps beside it. Older steps
//! come as the list beside it nears its top, and a step that isn't held is
//! looked for in the chat. A quick session's step is shown from the copy its
//! chat's list holds: no whole message is asked for.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use alfonso_chat::list::shown::Edge;
use alfonso_core::history::StepReading;
use alfonso_core::step_log::{self, Line};
use alfonso_core::wire::quick_chat::QuickChatKey;
use alfonso_core::wire::transcript::Key as ChatKey;
use rune::{El, GrowthSpec, Key, KeyEvent, Mods, Tx, col, el, row};

use super::{Dialog, Foot, Frame, Ground, Head, Hint, head_icon_button, head_tile};
use crate::icons;
use crate::panes::step_log::{self as log, Log, Sight, Stand, draw, stand};
use crate::shown::Shown;
use crate::source::chat_messages::Around;
use crate::source::quick_sessions::area::{self, visit::At};
use crate::state::{App, InWindow, Which, WindowId};
use crate::ui::scale::{S2, S4, S8, S12, S16};
use crate::ui::{BOLD, REGULAR};

const LIST: &str = "step-dialog-list";
const DETAIL: &str = "step-dialog-detail";
const LIST_W: f32 = 320.;
const ROW_H: f32 = 30.;
const HINTS: [Hint; 3] = [
    (&["↑", "↓"], "Pick step"),
    (&["c"], "Copy id"),
    (&["o"], "Show outputs whole"),
];

pub struct Opened {
    pub(crate) pane: u64,
    pub(crate) log: Log,
    /// The visit whose Step log opened it, for a quick session's step.
    at: Option<At>,
    origin: String,
    id: String,
    name: String,
    reveal: bool,
    full: HashSet<String>,
    outputs: HashMap<String, HashSet<usize>>,
    /// Whether the step was opened over a run's transcript from Analytics'
    /// Runs, whose steps each name their sender ([`step_log::run_line`]).
    run: bool,
    /// Which part of the chat the steps are from.
    stand: Stand,
    /// It opened before its step was found, so the row comes into sight later.
    sought: bool,
    /// The rows in sight in the list of steps.
    sight: Option<Sight>,
    /// The step's whole message is asked for once the step is stored.
    whole_due: bool,
}

impl Opened {
    fn new(
        (pane, log): (u64, Log),
        stand: Stand,
        at: Option<At>,
        id: String,
        name: String,
    ) -> Self {
        Self {
            pane,
            log,
            at,
            origin: id.clone(),
            id,
            name,
            reveal: true,
            full: HashSet::new(),
            outputs: HashMap::new(),
            run: false,
            sought: stand.goes(),
            stand,
            sight: None,
            whole_due: false,
        }
    }

    pub(super) fn origin(&self) -> String {
        log::head_key(self.pane, &self.origin)
    }

    /// The quick session's visit that opened it, if one did.
    pub(super) fn at(&self) -> Option<At> {
        self.at
    }

    /// How history shows the dialog again: the step it opened on, and the
    /// step picked now. A quick session's step is in no page's history.
    pub(super) fn reading(&self) -> Option<alfonso_core::history::Shown> {
        Some(alfonso_core::history::Shown::Step(StepReading {
            pane: self.pane,
            chat: self.log.chat()?.clone(),
            origin: self.origin.clone(),
            name: self.name.clone(),
            pick: self.id.clone(),
        }))
    }

    fn expanded(&self, part: usize) -> bool {
        self.full.contains(&self.id)
            || self
                .outputs
                .get(&self.id)
                .is_some_and(|p| p.contains(&part))
    }
}

/// The chats that the steps open in the window `which` keep whole and
/// counted: not a quick session's, which is held for its visit, and whose
/// harness and session may be another chat's too.
pub(crate) fn held_chats(s: &App, which: impl Which) -> impl Iterator<Item = &ChatKey> {
    held(s, which).filter_map(|view| view.log.chat())
}

/// Every step of a page's or a dialog's log open in the window `which`.
pub(crate) fn held(s: &App, which: impl Which) -> impl Iterator<Item = &Opened> {
    s.windows
        .get(which)
        .dialog
        .iter()
        .chain(s.windows.get(which).covered_dialogs.iter().map(|(d, _)| d))
        .filter_map(|dialog| match dialog {
            Dialog::Step(view) if view.at.is_none() => Some(view.as_ref()),
            _ => None,
        })
}

/// The step dialogs open in every window, each by how deep it is in its
/// window's stack.
pub(crate) fn open_steps(s: &App) -> Vec<(WindowId, usize)> {
    let mut all = Vec::new();
    for window in s.windows.ids() {
        let own = s.windows.get(window);
        let covered = own.covered_dialogs.iter().map(|(dialog, _)| Some(dialog));
        let stack = covered.chain([own.dialog.as_ref()]).enumerate();
        let steps = stack.filter(|(_, dialog)| matches!(dialog, Some(Dialog::Step(_))));
        all.extend(steps.map(|(depth, _)| (window, depth)));
    }
    all
}

fn at_depth(s: &mut App, window: WindowId, depth: usize) -> Option<&mut Opened> {
    let own = s.windows.get_mut(window);
    let covered = Shown::quiet(&mut own.covered_dialogs);
    let dialog = match covered.get_mut(depth) {
        Some((dialog, _)) => dialog,
        None => Shown::quiet(&mut own.dialog).as_mut()?,
    };
    match dialog {
        Dialog::Step(view) => Some(view),
        _ => None,
    }
}

/// Which part of its chat an open step's dialog reads, and what of it is in
/// sight.
pub(crate) fn stands(
    s: &mut App,
    window: WindowId,
    depth: usize,
) -> Option<(Log, Stand, Option<Sight>)> {
    let view = at_depth(s, window, depth)?;
    Some((view.log.clone(), view.stand.clone(), view.sight.clone()))
}

/// Notes where the dialog stands now, and has it drawn again when that shows
/// something else.
pub(crate) fn keep(s: &mut App, window: WindowId, depth: usize, stand: Stand) {
    let Some(view) = at_depth(s, window, depth) else {
        return;
    };
    let before = std::mem::replace(&mut view.stand, stand);
    if stand::shows_else(&before, &view.stand) {
        let own = s.windows.get_mut(window);
        let _: &mut Option<Dialog> = &mut own.dialog;
        let _: &mut Vec<_> = &mut own.covered_dialogs;
    }
}

/// Asks for the whole message of a step that was opened before it was stored,
/// or before it was found.
pub(crate) fn read_whole(s: &mut App, window: WindowId, depth: usize) {
    let Some(view) = at_depth(s, window, depth).filter(|view| view.whole_due) else {
        return;
    };
    let (log, around, id) = (
        view.log.clone(),
        view.stand.around().clone(),
        view.id.clone(),
    );
    let is_due = asks_whole(s, &log, &around, &id);
    if let Some(view) = at_depth(s, window, depth) {
        view.whole_due = is_due;
    }
}

/// Asks for the whole message of step `id`. True while the step isn't stored
/// yet, or not found: it is to be asked for later.
fn asks_whole(s: &mut App, log: &Log, around: &Around, id: &str) -> bool {
    let key = log.listed();
    let messages = s.data.peek_messages(&key, around.as_deref());
    let message = messages.and_then(|messages| messages.message(id));
    if message.is_none_or(|message| message.ordinal.is_none()) {
        return true;
    }
    s.read_step_exact(&key, around, id);
    false
}

fn active(s: &App, which: impl Which) -> Option<&Opened> {
    match &*s.windows.get(which).dialog {
        Some(Dialog::Step(view)) => Some(view),
        _ => None,
    }
}

fn active_mut(s: &mut App, which: impl Which) -> Option<&mut Opened> {
    match &mut *s.windows.get_mut(which).dialog {
        Some(Dialog::Step(view)) => Some(view),
        _ => None,
    }
}

/// Opens step `id` of the chat's end over what the window shows, without asking
/// for its whole message.
pub(crate) fn stage(
    s: &mut App,
    which: impl Which,
    pane: u64,
    key: ChatKey,
    id: String,
    name: String,
) {
    cover(s, which, (pane, Log::Chat(key)), Stand::default(), id, name);
}

fn cover(s: &mut App, which: impl Which, of: (u64, Log), stand: Stand, id: String, name: String) {
    let which = s.windows.id_of(which);
    let run = matches!(
        &*s.windows.get(which).dialog,
        Some(Dialog::RunTranscript(_))
    );
    let opened = Opened {
        run,
        ..Opened::new(of, stand, None, id, name)
    };
    s.cover_with_reader(which, Dialog::Step(Box::new(opened)), None);
}

/// Opens step `id` of quick session `chat` from the log in `pane` of the
/// visit window `tx` shows.
pub(crate) fn open_quick(
    s: &mut App,
    pane: u64,
    chat: &QuickChatKey,
    id: &str,
    name: &str,
    tx: &mut Tx,
) {
    let which = s.windows.id_of(tx.window_key());
    let Some(at) = area::visit(s, which)
        .filter(|visit| visit.holds(pane) && visit.shown.chat == *chat)
        .map(area::visit::Visit::at)
    else {
        return;
    };
    let log = Log::Quick(chat.clone());
    let Some(stand) = stand_for(s, which, pane, &log, id) else {
        return;
    };
    let whole_due = asks_whole(s, &log, stand.around(), id);
    let (id, name) = (id.to_owned(), name.to_owned());
    let opened = Opened {
        whole_due,
        ..Opened::new((pane, log), stand, Some(at), id, name)
    };
    s.cover_with_reader(which, Dialog::Step(Box::new(opened)), None);
    crate::ui::focus(tx, super::SURFACE);
    tx.instant();
}

/// Where step `id` is: in what the log in `pane` shows, at the chat's end, or
/// somewhere the dialog has to look for it. None where nobody can look, or
/// where the chat may not be read.
fn stand_for(s: &mut App, which: WindowId, pane: u64, log: &Log, id: &str) -> Option<Stand> {
    let chat = log.listed();
    if s.data.chat_list_is_forbidden(&chat) {
        return None;
    }
    for around in [log::around_in(s, which, pane, log), None] {
        s.data.tell_chat(&chat, &around);
        let messages = s.data.peek_messages(&chat, around.as_deref());
        if messages.is_some_and(|messages| messages.message(id).is_some()) {
            return Some(Stand::at(around));
        }
    }
    s.live.is_some().then(|| Stand::to(id))
}

pub(crate) fn open(s: &mut App, pane: u64, key: ChatKey, id: String, name: String, tx: &mut Tx) {
    let (which, log) = (s.windows.id_of(tx.window_key()), Log::Chat(key));
    let Some(stand) = stand_for(s, which, pane, &log, &id) else {
        return;
    };
    let due = asks_whole(s, &log, stand.around(), &id);
    cover(s, which, (pane, log), stand, id, name);
    if let Some(view) = active_mut(s, which) {
        view.whole_due = due;
    }
    crate::ui::focus(tx, super::SURFACE);
    tx.instant();
}

/// Reads the whole message of each open step again when nothing of that read
/// is left: the connection to its computer was replaced while it was under
/// way, or wasn't there yet as the step opened. A read that failed is kept, so
/// it goes again only as the person opens the step.
pub(crate) fn read_cut_off(s: &mut App) {
    if s.sample()
        || !s
            .live
            .as_ref()
            .is_some_and(|live| live.here_conn().is_some())
    {
        return;
    }
    for window in s.windows.ids() {
        let Some((key, around, id)) = active(s, window)
            .and_then(|view| Some((view.log.chat()?, view.stand.around(), &view.id)))
            .filter(|(key, _, id)| s.data.exact_steps.of(key, id).is_none())
            .map(|(key, around, id)| (key.clone(), around.clone(), id.clone()))
        else {
            continue;
        };
        s.read_step_exact(&key, &around, &id);
    }
}

/// Opens the dialog again as going back or forward reaches it, on the step
/// it was opened on, then picks the step the person had picked. Returns
/// whether it opened.
pub(crate) fn reopen(s: &mut App, reading: &StepReading, tx: &mut Tx) -> bool {
    let StepReading {
        pane,
        chat,
        origin,
        name,
        pick,
    } = reading.clone();
    open(s, pane, chat.clone(), origin.clone(), name, tx);
    if !active(s, tx.window_key()).is_some_and(|view| view.log == chat && view.origin == origin) {
        return false;
    }
    select(s, &pick, tx);
    true
}

pub(crate) fn show_output(s: &mut App, which: impl Which, part: usize) {
    if let Some(view) = active_mut(s, which) {
        view.outputs
            .entry(view.id.clone())
            .or_default()
            .insert(part);
    }
}

fn select(s: &mut App, id: &str, tx: &mut Tx) {
    let Some(view) = active(s, tx.window_key()) else {
        return;
    };
    if view.id == id {
        return;
    }
    let (log, mut stand) = (view.log.clone(), view.stand.clone());
    let messages = s
        .data
        .peek_messages(&log.listed(), stand.around().as_deref());
    if messages.is_none_or(|messages| messages.message(id).is_none()) {
        stand = Stand::to(id);
    }
    let due = asks_whole(s, &log, stand.around(), id);
    if let Some(view) = active_mut(s, tx.window_key()) {
        view.id = id.into();
        view.stand = stand;
        view.whole_due = due;
        view.reveal = view.stand.goes();
    }
    tx.scroll_into_view_in(LIST, list_row_key(id));
    tx.scroll_to_instant(DETAIL, 0., 0.);
    crate::ui::focus(tx, super::SURFACE);
    tx.instant();
}

fn move_pick(s: &mut App, by: isize, tx: &mut Tx) {
    let Some(view) = active(s, tx.window_key()) else {
        return;
    };
    let Some(steps) = view.log.steps(s, view.stand.around()) else {
        return;
    };
    let ids: Vec<_> = step_log::steps_of(steps.messages.all())
        .map(|(_, m)| m.message_id.as_str())
        .collect();
    let Some(at) = ids.iter().position(|&id| id == view.id) else {
        return;
    };
    // At the first step held the pick stays, by its message's name: older steps
    // are on their way, since the list is at its top.
    let next = at.saturating_add_signed(by).min(ids.len() - 1);
    let id = ids[next].to_owned();
    select(s, &id, tx);
}

pub(super) fn key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.mods != Mods::default() {
        return false;
    }
    match &ev.key {
        Key::Up => move_pick(s, -1, tx),
        Key::Down => move_pick(s, 1, tx),
        Key::Text(letter) if letter == "c" => {
            if let Some(view) = active(s, tx.window_key()) {
                crate::panes::document::copy_text(s, view.id.clone(), tx);
            }
        }
        Key::Text(letter) if letter == "o" => {
            if let Some(view) = active_mut(s, tx.window_key())
                && !view.full.remove(&view.id)
            {
                view.full.insert(view.id.clone());
            }
        }
        _ => return false,
    }
    true
}

pub(super) fn draw(s: &InWindow, view: &Opened, [wide, high]: [f32; 2]) -> Frame {
    let window = s.id();
    let p = &s.palette;
    let width = alfonso_core::panes::ask_dialog::width_in(None, 1240., wide);
    let height = alfonso_core::panes::work_side::dialog_height(high);
    let of = (&view.log, view.stand.around());
    let mut step = log::step(s, of, &view.id, view.run, |part| view.expanded(part));
    if let Some((_, Some(opened))) = &mut step
        && let Some(steps) = view.log.steps(s, view.stand.around())
    {
        step_log::follow_calls(opened, steps.messages, &view.id);
    }
    let line = step.as_ref().map(|(line, _)| line);
    let title = line.map_or_else(|| "Step".to_owned(), |line| line.label.clone());
    let mut head = Head::new(s, title.clone());
    head.subtitle = line.map(|line| {
        format!(
            "{} · {}",
            view.name,
            line.dated(s.fleet_model().now, s.zone())
        )
    });
    let reasoning = line.is_some_and(|line| line.reasoning.is_some());
    head.tile = Some(head_tile(
        if reasoning {
            &icons::BRAIN
        } else {
            &icons::SQUARE_TERMINAL
        },
        p.sheet_2,
        p.ink_2,
    ));
    if let Some(figures) = line.and_then(|line| line.figures.as_ref()) {
        head.commands.push(
            draw::words(figures.tokens.clone(), 12., REGULAR, p.ink_3)
                .role("label")
                .label(figures.tokens_label.clone())
                .nowrap()
                .mr(6.),
        );
    }
    let list = steps_list(s, view);
    if let Some((at, total)) = list.position {
        let earlier = at > 0 || list.goes_on_above;
        head.commands.push(
            row()
                .gap(S2)
                .center_y()
                .child(head_icon_button(
                    s,
                    "step-before",
                    "The step before",
                    &icons::CHEVRON_LEFT,
                    !earlier,
                    |s, tx| move_pick(s, -1, tx),
                ))
                .child(
                    draw::words(format!("{} of {total}", at + 1), 12., REGULAR, p.ink_3)
                        .mx(4.)
                        .nowrap(),
                )
                .child(head_icon_button(
                    s,
                    "step-after",
                    "The step after",
                    &icons::CHEVRON_RIGHT,
                    at + 1 == total,
                    |s, tx| move_pick(s, 1, tx),
                )),
        );
    }
    let around = draw::Around {
        time: &|began| s.dialogs_running_time(began, "\u{2014}"),
        pane: view.pane,
        key: &view.log,
        id: &view.id,
        p,
    };
    let detail = match step {
        Some((_, Some(body))) => draw::body(body, &around),
        Some((line, None)) => draw::words(line.text, 13., REGULAR, p.danger)
            .wrap()
            .padding(S16),
        None => missing(s, view),
    };
    Frame {
        width,
        label: title,
        ground: Ground::Flat(p.sheet),
        focus_surface: true,
        scroll: false,
        head,
        body: row()
            .key("step-dialog")
            .w_full()
            .h(height)
            .min_h(0.)
            .shrink()
            .child(
                col()
                    .key(LIST)
                    .w(LIST_W)
                    .max_w(width * 0.5)
                    .h_full()
                    .min_h(0.)
                    .role("group")
                    .label("Steps")
                    .scroll(rune::ScrollSpec::default())
                    .on_layout_tx(reveal_selection)
                    .child(list.rows),
            )
            .child(el().w(1.).h_full().fill(p.rule))
            .child(
                col()
                    .key(DETAIL)
                    .grow(1.)
                    .min_w(0.)
                    .h_full()
                    .min_h(0.)
                    .fill(p.recessed)
                    .role("group")
                    .label("Step details")
                    .selection_enabled(!s.windows.get(window).gate.looks_only())
                    .scroll(rune::ScrollSpec::default())
                    .child(col().w_full().py(S8).child(detail)),
            ),
        foot: Foot::new(HINTS),
    }
}

fn reveal_selection(s: &mut App, _: [f32; 4], tx: &mut Tx) {
    // While the step is still looked for, no row can be shown.
    let shows = |view: &&Opened| view.reveal && !view.stand.goes();
    let Some(view) = active(s, tx.window_key()).filter(shows) else {
        return;
    };
    tx.scroll_into_view_in(LIST, list_row_key(&view.id));
    if let Some(Dialog::Step(view)) = Shown::quiet(&mut s.windows.get_mut(tx.window_key()).dialog) {
        view.reveal = false;
    }
}

fn list_row_key(id: &str) -> String {
    format!("step-dialog-row-{id}")
}

/// What stands in the place of a step that isn't there: that the chat can't be
/// read, that it doesn't have the step, or that it is still looked for.
fn missing(s: &InWindow, view: &Opened) -> El {
    let p = &s.palette;
    let say = |words: &str| draw::words(words, 13., REGULAR, p.ink_3).padding(S16);
    if let Some(why) = s.data.chat_list_words(&view.log.listed()) {
        return say(&why).wrap().role("status");
    }
    match view.stand.is_gone() {
        true => say(step_log::STEP_GONE).wrap().role("status"),
        false => say("Reading…"),
    }
}

struct List {
    rows: El,
    position: Option<(usize, usize)>,
    goes_on_above: bool,
}

fn steps_list(s: &InWindow, view: &Opened) -> List {
    let window = s.id();
    let list = col().w_full().py(S4);
    let around = view.stand.around();
    let Some(log::Steps { messages, in_turn }) = view.log.steps(s, around) else {
        return List {
            rows: list,
            position: None,
            goes_on_above: false,
        };
    };
    let at = Arc::new(
        step_log::steps_of(messages.all())
            .map(|(at, _)| at)
            .collect::<Vec<_>>(),
    );
    let count = at.len();
    let position = at
        .iter()
        .position(|&i| messages.all()[i].message_id == view.id)
        .map(|i| (i, count));
    let by_key = at.clone();
    let by_sight = at.clone();
    let keys = (view.log.clone(), around.clone());
    let build = keys.clone();
    let seen = (view.pane, keys.clone());
    // A row shows its step's time alone under a line naming the step's day,
    // so the rows are built again when today becomes another day.
    let today = alfonso_core::panes::room::day_of(s.fleet_model().now, s.zone());
    let version = (keys.clone(), messages.version(), in_turn, today);
    let run = view.run;
    // It mounts when the list shows the part of the chat with the step: only then
    // is there a row to bring into sight.
    let arrives = view.sought.then(|| {
        let place = around.as_deref().unwrap_or("end");
        el().key(format!("step-dialog-at-{place}"))
            .on_mount(|s: &mut App, tx: &mut Tx| reveal_selection(s, [0.; 4], tx))
    });
    let rows = list.children(arrives).child(
        col()
            .w_full()
            .growth(GrowthSpec::default())
            .virtual_rows(
                count,
                ROW_H,
                move |s: &App, row| {
                    Cow::Owned(
                        keys.0
                            .steps(s, &keys.1)
                            .and_then(|steps| steps.messages.all().get(by_key[row]))
                            .map(|message| list_row_key(&message.message_id))
                            .unwrap_or_default(),
                    )
                },
                move |s: &App, row| {
                    // Rune builds the rows in sight later, handing each the app.
                    let s = &InWindow::new(s, window);
                    let Some(steps) = build.0.steps(s, &build.1) else {
                        return el();
                    };
                    let messages = steps.messages.all();
                    let index = at[row];
                    let Some(message) = messages.get(index) else {
                        return el();
                    };
                    let zone = s.zone();
                    let line = if run {
                        step_log::run_line(messages, index, in_turn, None, zone)
                    } else {
                        step_log::line(messages, index, in_turn, None, zone)
                    };
                    let Some(line) = line else {
                        return el();
                    };
                    let day = step_log::day_line(messages, index, s.fleet_model().now, s.zone());
                    let step = list_row(s, line, &message.message_id);
                    let whole = match day {
                        Some(day) => col()
                            .w_full()
                            .child(draw::day_line(day, &s.palette))
                            .child(step),
                        None => step,
                    };
                    match row == 0 && steps.messages.above() == Edge::More {
                        true => log::holds_no_place(whole),
                        false => whole,
                    }
                },
            )
            .virtual_rows_version(version)
            .virtual_overscan(0., 0.)
            .on_visible_rows(move |s: &mut App, visible| {
                let (pane, (log, around)) = &seen;
                // A list is laid out once from its top before it goes to the
                // step it opened on. Nobody reads those rows, and nothing above
                // them is asked for.
                let is_on_its_way = position.is_some_and(|(row, _)| !visible.contains(&row));
                if is_on_its_way && is_unseen(s, window, (*pane, log)) {
                    return false;
                }
                let steps = log.steps(s, around);
                let sight = steps.and_then(|steps| Sight::new(steps.messages, &by_sight, &visible));
                if saw(s, window, (*pane, log), sight) {
                    s.wake_for_poll();
                }
                false
            }),
    );
    List {
        rows,
        position,
        goes_on_above: messages.above() == Edge::More,
    }
}

/// Whether the window's step dialog on this log has had no rows in sight yet.
fn is_unseen(s: &App, window: WindowId, of: (u64, &Log)) -> bool {
    s.windows.has(window)
        && active(s, window)
            .is_some_and(|view| (view.pane, &view.log) == of && view.sight.is_none())
}

/// The rows in sight now in the dialogs on this log. True when one has
/// something else to say of what it reads. No draw reads it.
fn saw(s: &mut App, window: WindowId, of: (u64, &Log), sight: Option<Sight>) -> bool {
    // A window that has just closed can still lay out its last frame.
    let Some(own) = s.windows.live_mut(window) else {
        return false;
    };
    let covered = Shown::quiet(&mut own.covered_dialogs).iter_mut();
    let dialogs = covered.map(|(dialog, _)| dialog);
    let mut changed = false;
    for dialog in dialogs.chain(Shown::quiet(&mut own.dialog).as_mut()) {
        if let Dialog::Step(view) = dialog
            && (view.pane, &view.log) == of
            && view.sight != sight
        {
            view.sight.clone_from(&sight);
            changed = true;
        }
    }
    changed
}

fn list_row(s: &InWindow, line: Line, id: &str) -> El {
    let window = s.id();
    let p = &s.palette;
    let picked = active(s, window).is_some_and(|view| view.id == id);
    let id = id.to_owned();
    row()
        .w_full()
        .min_w(0.)
        .shrink()
        .h(ROW_H)
        .px(S12)
        .gap(S8)
        .center_y()
        .role("button")
        .label(format!("{} · {}", line.time, line.label))
        .focusable(true)
        .tab_index(-1)
        .focus_selected(picked)
        .fill(if picked { p.neutral_wash } else { p.sheet })
        .hover(if picked { p.neutral_wash } else { p.sheet_2 })
        .on_press(move |s: &mut App, tx: &mut Tx| select(s, &id, tx))
        .child(draw::mono(line.time, 11.5, REGULAR, p.ink_3).nowrap())
        .children(
            line.reasoning
                .map(|_| crate::ui::icon(&icons::BRAIN, 12., p.reasoning)),
        )
        .children(
            line.from
                .map(|from| draw::words(from, 12.5, BOLD, p.ink).nowrap()),
        )
        .child(
            draw::words(line.text, 12.5, REGULAR, p.ink)
                .min_w(0.)
                .shrink()
                .grow(1.)
                .truncate(),
        )
}
