//! A project's Dreamer tab: its tasks in a list on the left, and the runs
//! of the task picked there on the right, each list scrolling on its own.

use alfonso_core::magic_context::{
    dispatch::{EARLIER_CHANGE_WAITS, TRY_AGAIN},
    panes::change_there,
};
use alfonso_core::phrases::capitalized;
use alfonso_core::{
    magic_context::dreamer::{self, Mark, MoreRuns, RunRow, TaskState},
    model::left_phrase,
    spoken,
    wire::{commands::AppPreviewRequest, memories::DreamerStatus},
};
use rune::{Color, Cursor, El, ScrollSpec, Span, TextStyle, Tx, col, el, row, text};

use crate::{
    icons::{CIRCLE_ALERT, CIRCLE_DASHED, TRIANGLE_ALERT, UNDO_2},
    state::{
        App,
        magic_context::{Seen, Slot, TabLine},
    },
    ui::{MEDIUM, REGULAR, SEMIBOLD, icon, label, pressable},
};

use super::{TAB_LIST, available, bind_command, button, chevron, control};
use crate::state::InWindow;
use crate::ui::scale::{
    BODY, CAPTION, CONTROL_CHIP, CONTROL_REGULAR, HEADING, LABEL, META, RADIUS_CARD, RADIUS_CHIP,
    S2, S4, S6, S8, S10, S12, S16, S24, TEXT, TITLE,
};

/// The list of a project's tasks, beside the list of the picked task's runs
/// (`TAB_LIST`).
pub(super) const TASK_LIST: &str = "mc-dreamer-tasks";
const OPEN_SETTINGS: &str = "mc-dreamer-open-settings";
/// The row of the heading over the tasks.
const TASKS_ROW: &str = "mc-tasks";
/// The link to Settings over the tasks.
const SETTINGS_LINK: &str = "mc-dreamer-settings";
/// The end of the list of runs: the words while an older page is read, or
/// the button that reads one.
const MORE_RUNS: &str = "mc-more-runs";
/// The tasks take this share of the tab's width, and no more than `TASKS_MOST`.
const TASKS_SHARE: f32 = 0.4;
const TASKS_MOST: f32 = 430.;
/// How far the words of the list of tasks stand in from its sides.
const TASKS_INSET: f32 = 20.;
/// How far a task card's ground reaches out past those words.
const CARD_OUTSET: f32 = 9.;
/// How far a card's words stand further in, clear of its rounded corners.
const CARD_WORDS: f32 = 6.;
/// The list of tasks keeps this far in from its sides, so a card's ground
/// reaches `CARD_OUTSET` past the words of the heading over it.
pub(super) const TASKS_EDGE: f32 = TASKS_INSET - CARD_OUTSET;
/// The list of runs stands this far from the hairline before it, so its
/// words start `S24` from where the list of tasks ends, as designed.
pub(super) const RUNS_START: f32 = S24 - 1.;
/// The room under the heading over the runs, down to the first run's rule.
const RUNS_HEADING_BELOW: f32 = 14.;
/// The words of a status mark: the size of `META`, a step bolder so they
/// read on their ground.
const MARK_WORDS: TextStyle = TextStyle {
    weight: MEDIUM,
    ..META
};
/// The icon in a task's status mark.
const MARK_GLYPH: f32 = 12.;
/// How wide a run's start ("2h ago") stands, so the status marks after it
/// line up down the list.
const STARTED_WIDTH: f32 = 75.;

fn status<'a>(seen: Seen<'a>) -> Option<&'a DreamerStatus> {
    seen.dreamer()
}

fn is_idle(seen: Seen) -> bool {
    dreamer::idle(status(seen), seen.runs())
}

pub(super) fn idle_view(s: &InWindow) -> Option<El> {
    is_idle(s.magic()).then(|| {
        col()
            .key("mc-dreamer-idle")
            .w_full()
            .grow(1.)
            .min_h(0.)
            .min_w(0.)
            .scroll(ScrollSpec::default())
            .child(
                idle_words(s, status(s.magic()), OPEN_SETTINGS, None)
                    .px(S24)
                    .pt(28.)
                    .pb(S12),
            )
    })
}

/// What a project's dreamer says when it has no tasks: why, as Magic
/// Context's status tells it, and a button to the Magic Context settings,
/// where the projects it maintains are listed. The Dreamer tab and a
/// Dreamer pane both show it; `button_key` keys the button, so two in one
/// window stay apart. For a paired computer's dreamer, `computer` names it,
/// and a line says to make the change there in place of the button.
pub(super) fn idle_words(
    s: &App,
    status: Option<&DreamerStatus>,
    button_key: &str,
    computer: Option<&str>,
) -> El {
    let (title, note) = dreamer::idle_words(status);
    col()
        .gap(S8)
        .items_start()
        .min_w(0.)
        .child(label(title, 13., MEDIUM, s.palette.ink).min_w(0.).wrap())
        .child(
            label(note, 12., REGULAR, s.palette.ink_2)
                .font(TextStyle::new(12., REGULAR).lh(19.))
                .w_full()
                .max_w(520.)
                .min_w(0.)
                .wrap(),
        )
        .child(match computer {
            Some(computer) => styled(change_there(computer), TEXT, s.palette.ink_3)
                .min_w(0.)
                .wrap(),
            None => button(s, button_key, dreamer::OPEN_SETTINGS, open_settings).mt(4.),
        })
}

fn open_settings(s: &mut App, tx: &mut Tx) {
    use alfonso_core::panes::settings::{MAGIC_CONTEXT, Page};
    crate::panes::settings::open(s, Page::Module(MAGIC_CONTEXT.into()), tx);
}

/// The two lists side by side: the tasks on their own ground, a hairline,
/// and the runs taking the rest of the width.
pub(super) fn body(s: &InWindow, tasks: El, runs: El) -> El {
    let title = status(s.magic()).map_or_else(|| dreamer::TASKS.into(), dreamer::tasks_title);
    row()
        .w_full()
        .grow(1.)
        .min_w(0.)
        .min_h(0.)
        .child(
            col()
                .w_frac(TASKS_SHARE)
                .max_w(TASKS_MOST)
                .h_full()
                .min_h(0.)
                .fill(s.palette.recessed)
                .role("group")
                .label(title)
                .child(tasks),
        )
        .child(el().w(1.).h_full().fill(s.palette.rule))
        .child(col().grow(1.).h_full().min_w(0.).min_h(0.).child(runs))
}

/// The rows of the list of tasks: the tasks the status lists, then those
/// only past runs name.
pub(super) fn task_lines(seen: Seen) -> Vec<TabLine> {
    if is_idle(seen) {
        return Vec::new();
    }
    let mut lines = vec![TabLine::Tasks];
    match status(seen) {
        None => lines.push(TabLine::TasksReading),
        Some(status) => {
            lines.extend((0..status.tasks.len()).map(TabLine::Task));
            lines.extend((0..seen.past_tasks().len()).map(TabLine::PastTask));
        }
    }
    lines
}

/// The rows of the list of the picked task's runs, with the opened run's
/// detail under it, and the end of the list while older pages remain.
pub(super) fn run_lines(seen: Seen) -> Vec<TabLine> {
    if is_idle(seen) {
        return Vec::new();
    }
    let mut lines = vec![TabLine::Runs];
    let (Some(page), Some(task)) = (seen.runs(), seen.picked_task()) else {
        lines.push(TabLine::RunsReading);
        return lines;
    };
    for at in dreamer::task_runs(page, task) {
        lines.push(TabLine::Run(at));
        if seen.view.tabs.run == Some(page.runs[at].id)
            && let Some(detail) = seen.run_detail()
        {
            lines.push(TabLine::Changed);
            lines.extend(
                detail
                    .changed_memory_ids
                    .iter()
                    .copied()
                    .map(TabLine::Change),
            );
            lines.push(TabLine::Dropped);
            lines.extend((0..detail.dropped.len()).map(TabLine::Reason));
            lines.push(TabLine::Models);
        }
    }
    lines.extend(page.next.is_some().then_some(TabLine::MoreRuns));
    lines
}

pub(super) use alfonso_core::magic_context::run_key;

fn task_key(at: usize) -> String {
    format!("mc-task-{at}")
}

fn past_task_key(at: usize) -> String {
    format!("mc-past-task-{at}")
}

fn run_now_key(at: usize) -> String {
    format!("mc-run-now-{at}")
}

pub(super) fn line_key(seen: Seen, line: TabLine) -> String {
    match line {
        TabLine::Tasks => TASKS_ROW.into(),
        TabLine::TasksReading => "mc-tasks-reading".into(),
        TabLine::Task(at) => task_key(at),
        TabLine::PastTask(at) => past_task_key(at),
        TabLine::Runs => "mc-runs".into(),
        TabLine::RunsReading => "mc-runs-reading".into(),
        TabLine::Run(at) => run_key(seen.runs().unwrap().runs[at].id),
        TabLine::Changed => "mc-run-changed".into(),
        TabLine::Change(id) => format!("mc-change-{id}"),
        TabLine::Dropped => "mc-run-not-applied".into(),
        TabLine::Reason(at) => format!("mc-run-reason-{at}"),
        TabLine::Models => "mc-run-models".into(),
        TabLine::MoreRuns => MORE_RUNS.into(),
    }
}

/// The row of the list of tasks that holds the control keyed `key`, as the
/// list keys its rows, so the keyboard can bring a control into sight
/// while its row is not built.
pub(super) fn task_slot(key: &str) -> String {
    let row = match key.strip_prefix("mc-run-now-") {
        Some(at) => format!("mc-task-{at}"),
        None if key == SETTINGS_LINK => TASKS_ROW.into(),
        None => key.to_owned(),
    };
    format!("slot-{row}")
}

pub(super) fn notice(s: &App, status: &DreamerStatus) -> El {
    let Some(title) = dreamer::notice_title(status) else {
        return el().h(0.);
    };
    row()
        .w_full()
        .min_w(0.)
        .items_start()
        .gap(S8)
        .px(S10)
        .py(S8)
        .radius(6.)
        .border(1., s.palette.ask_rule)
        .border_layout()
        .fill(s.palette.ask_wash)
        .child(icon(&TRIANGLE_ALERT, 14., s.palette.ask_ink).a11y_hidden())
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .shrink()
                .gap(3.)
                .child(
                    label(title, 12., SEMIBOLD, s.palette.ink)
                        .min_w(0.)
                        .truncate(),
                )
                .children(dreamer::notices(status).take(3).map(|notice| {
                    label(notice, 12., REGULAR, s.palette.ink_2)
                        .min_w(0.)
                        .wrap()
                })),
        )
}

/// `words` in the type style `style`, in `ink`.
fn styled(words: impl Into<String>, style: TextStyle, ink: Color) -> El {
    text(words.into()).font(style).color(ink).min_w(0.)
}

/// A status mark: its words on a quiet ground of their tone, after an icon
/// when `glyph` names one. `ground` stands in for the tone's own ground,
/// where the mark sits on a picked card's wash.
fn mark(s: &App, mark: Mark, words: String, glyph: bool, ground: Option<Color>) -> El {
    let c = &s.kit.c;
    let (ink, fill, icon_of) = match mark {
        Mark::Running => (c.info.fg, c.info.bg, Some(&CIRCLE_DASHED)),
        Mark::Done => (c.success.fg, c.success.bg, None),
        Mark::Failed => (c.danger.fg, c.danger.bg, Some(&CIRCLE_ALERT)),
        Mark::Quiet => (s.palette.ink_2, s.palette.neutral_wash, None),
    };
    row()
        .h(CONTROL_CHIP)
        .px(S8)
        .gap(S6)
        .items_center()
        .radius(RADIUS_CHIP)
        .fill(ground.unwrap_or(fill))
        .min_w(0.)
        .shrink()
        .role("label")
        .label(words.clone())
        .children(
            icon_of
                .filter(|_| glyph)
                .map(|glyph| icon(glyph, MARK_GLYPH, ink).a11y_hidden()),
        )
        .child(
            styled(words, MARK_WORDS, ink)
                .nowrap()
                .truncate()
                .a11y_hidden(),
        )
}

fn show_command(
    s: &InWindow,
    slot: Slot,
    key: &str,
    words: &str,
    spoken: &str,
    params: AppPreviewRequest,
) -> El {
    if available(s, slot, &params) {
        let glyph = matches!(slot, Slot::Run(_)).then_some(&UNDO_2);
        return bind_command(s, slot, key, spoken, Some(params), None, |ready, said| {
            // Try again takes the place of the button's own words.
            let words = if said == TRY_AGAIN { said } else { words };
            control(s, key, words, super::Weight::Plain, glyph, ready).label(said)
        });
    }
    let notice = s.magic().view.commands.get(&slot).and_then(|dispatch| {
        if dispatch.unsettled(&params.id).is_some() {
            Some(EARLIER_CHANGE_WAITS)
        } else {
            dispatch.words(&params)
        }
    });
    col()
        .min_w(0.)
        .shrink()
        .children(notice.map(|notice| styled(notice, META, s.palette.ink_3).wrap()))
}

pub(super) fn next_words(state: TaskState, now: i64) -> String {
    match state {
        TaskState::Scheduled {
            due_at_ms: Some(at),
        }
        | TaskState::Waiting { until_ms: at } => left_phrase(at, now),
        _ => "—".into(),
    }
}

/// The name a task goes by: the status's name for it while it lists the
/// task, else the words of its id.
fn task_name(seen: Seen, id: &str) -> String {
    status(seen)
        .and_then(|status| dreamer::compact_tasks(status).find(|task| task.id == id))
        .map_or_else(|| dreamer::task_words(id), |task| task.name)
}

/// Shows the runs of the task `id` in the window pressed in, closing the
/// run opened for another task. The list of runs is keyed by its task
/// (`runs_scroll`), so the new task's runs start at their top.
fn pick(s: &mut App, id: &str, tx: &mut Tx) {
    let window = tx.window_key();
    let shown = s.magic_context(window).picked_task().map(str::to_owned);
    if shown.as_deref() != Some(id) {
        s.windows
            .get_mut(window)
            .magic
            .tabs
            .pick_task(id, shown.as_deref());
        s.wake_for_poll();
    }
}

/// Opens the run `id` in the window `window`, or closes it. The task shown
/// stays picked, so closing a run never shows another task's runs.
pub(super) fn toggle_run(s: &mut App, window: crate::state::WindowId, id: u64) {
    let shown = s.magic_context(window).picked_task().map(str::to_owned);
    let view = &mut s.windows.get_mut(window).magic;
    if view.tabs.task.is_none() {
        view.tabs.task = shown;
    }
    view.toggle_run(id);
    s.wake_for_poll();
}

/// The key of the scrolling list of runs, which names the task it shows,
/// so another task's runs start at their top.
pub(super) fn runs_scroll(seen: Seen) -> String {
    format!("{TAB_LIST}-{}", seen.picked_task().unwrap_or_default())
}

/// The heading over the tasks, with the link to Settings at its end.
fn tasks_heading(s: &App) -> El {
    let link = pressable(
        row()
            .key(SETTINGS_LINK)
            .role("button")
            .label(dreamer::OPEN_SETTINGS)
            .focusable(true)
            .cursor(Cursor::Pointer)
            .child(styled(dreamer::SETTINGS, LABEL, s.palette.link_ink).nowrap()),
        open_settings,
    );
    row()
        .w_full()
        .min_w(0.)
        .items_center()
        .gap(S8)
        .px(CARD_OUTSET)
        .pb(S16)
        .child(
            styled(dreamer::TASKS, HEADING, s.palette.ink)
                .nowrap()
                .truncate()
                .grow(1.)
                .shrink(),
        )
        .child(link)
}

/// A task's card. The whole card picks the task: a control under its
/// words, as wide and high as the card, so its words and its Run now keep
/// their own presses. `spoken` names the task for assistive technology.
fn card(s: &App, key: String, id: &str, picked: bool, spoken: String, parts: Vec<El>) -> El {
    let id = id.to_owned();
    let face = el()
        .key(key)
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .radius(RADIUS_CARD)
        .role("button")
        .label(spoken)
        .checked(picked)
        .focusable(true)
        .cursor(Cursor::Pointer);
    let face = if picked {
        face
    } else {
        face.hover_fill(s.palette.neutral_wash)
    };
    let card = col()
        .w_full()
        .min_w(0.)
        .px(CARD_OUTSET + CARD_WORDS)
        .pt(S10)
        .pb(S12)
        .radius(RADIUS_CARD)
        .child(pressable(face, move |s, tx| pick(s, &id, tx)))
        .children(parts);
    if picked {
        card.fill(s.palette.picked_wash)
    } else {
        card
    }
}

/// A task the status lists: its name, what it does, its schedule and next
/// run, how it last ran with Run now beside that, and every reason it
/// gives for its state.
fn task_card(s: &InWindow, at: usize, status: &DreamerStatus) -> El {
    let Some(task) = dreamer::task_rows(status).nth(at) else {
        return el();
    };
    let seen = s.magic();
    let p = &s.palette;
    let now = s.model.now;
    let name = task.task.name.clone();
    let picked = seen.picked_task() == Some(task.task.id);
    let last = dreamer::last_words(&task, now);
    let spoken = match &last {
        Some((_, words)) => format!("{name}, {words}"),
        None => name.clone(),
    };
    let action = seen.task_action(at).map(|(_, request)| {
        show_command(
            s,
            Slot::Task(at),
            &run_now_key(at),
            dreamer::RUN_NOW,
            &format!("{}: {name}", dreamer::RUN_NOW),
            request,
        )
    });
    let mut parts = vec![styled(name.clone(), TITLE, p.ink).nowrap().truncate()];
    if let Some(description) = task.description.filter(|text| *text != name) {
        parts.push(styled(description, TEXT, p.ink_2).wrap().mt(S6));
    }
    if let Some(when) = dreamer::when_words(&task, now) {
        parts.push(styled(when, META, p.ink_3).wrap().mt(S6));
    }
    if last.is_some() || action.is_some() {
        let ground = (picked && matches!(&last, Some((Mark::Running, _)))).then_some(p.sheet);
        parts.push(
            row()
                .w_full()
                .min_w(0.)
                .min_h(CONTROL_REGULAR)
                .items_center()
                .gap(S8)
                .mt(S6)
                .children(last.map(|(tone, words)| mark(s, tone, words, true, ground)))
                .child(el().grow(1.))
                .children(action),
        );
    }
    let troubles = dreamer::troubles(status, at);
    if !troubles.is_empty() {
        parts.push(
            col()
                .w_full()
                .min_w(0.)
                .gap(S4)
                .mt(S6)
                .children(troubles.into_iter().map(|trouble| {
                    let ink = if trouble.failure { p.danger } else { p.ink_2 };
                    styled(trouble.words, TEXT, ink).wrap()
                })),
        );
    }
    card(s, task_key(at), task.task.id, picked, spoken, parts)
}

/// A task only past runs name: Magic Context no longer lists it, so it
/// can't be run, but its runs stay reachable.
fn past_task_card(s: &InWindow, at: usize, id: &str) -> El {
    let name = dreamer::task_words(id);
    let picked = s.magic().picked_task() == Some(id);
    let parts = vec![
        styled(name.clone(), TITLE, s.palette.ink)
            .nowrap()
            .truncate(),
    ];
    card(s, past_task_key(at), id, picked, name, parts)
}

/// The heading over the picked task's runs.
fn runs_heading(s: &InWindow) -> El {
    let seen = s.magic();
    let name = seen.picked_task().map(|id| task_name(seen, id));
    styled(
        dreamer::runs_heading(name.as_deref()),
        HEADING,
        s.palette.ink,
    )
    .nowrap()
    .truncate()
    .pb(RUNS_HEADING_BELOW)
}

fn run(s: &InWindow, project: &str, at: usize) -> El {
    let seen = s.magic();
    let p = &s.palette;
    let row_data = &seen.runs().unwrap().runs[at];
    let run = RunRow::from(row_data);
    let task_name = task_name(seen, &row_data.task);
    let started = capitalized(&alfonso_core::model::ago_phrase(
        s.model.now,
        run.started_at_ms,
    ));
    let open = seen.view.tabs.run == Some(run.id);
    let id = run.id;
    let outcome = run.outcome.words();
    let control = row()
        .key(run_key(id))
        .role("button")
        .label(format!("{task_name}, {outcome}, {started}"))
        .expanded(open)
        .focusable(true)
        .cursor(Cursor::Pointer)
        .grow(1.)
        .min_w(0.)
        .shrink()
        .h(CONTROL_REGULAR)
        .gap(S12)
        .items_center()
        .hover_fill(p.sheet_2)
        .child(chevron(s, open))
        .child(
            styled(started, TITLE, p.ink)
                .nowrap()
                .truncate()
                .w(STARTED_WIDTH)
                .shrink(),
        )
        .child(mark(s, run.outcome.into(), outcome.into(), false, None));
    let undo = run.undo(project).map(|(_, request)| {
        show_command(
            s,
            Slot::Run(id),
            &format!("mc-undo-run-{id}"),
            dreamer::UNDO_RUN,
            dreamer::UNDO_RUN,
            request,
        )
    });
    let facts = dreamer::run_facts(&run);
    let counts = open.then(|| dreamer::change_counts(&run)).flatten();
    let under = |words: String| styled(words, TEXT, p.ink_2).wrap().ml(S24);
    col()
        .w_full()
        .min_w(0.)
        .pt(S8)
        .pb(S12)
        .child(el().absolute(0., 0.).w_full().h(1.).fill(p.rule))
        .child(
            row()
                .w_full()
                .min_w(0.)
                .items_center()
                .gap(S8)
                .child(pressable(control, move |s, tx| {
                    let window = s.windows.id_of(tx.window_key());
                    toggle_run(s, window, id);
                }))
                .children(undo),
        )
        .children(facts.map(|facts| under(facts).mt(S2)))
        .children(counts.map(under))
}

/// Opens a memory a pane or a run names on the Magic Context page of the
/// window it was pressed in.
pub(super) fn open_memory(s: &mut App, project: String, id: u64, tx: &mut Tx) {
    use alfonso_core::magic_context::place::{Destination, TITLE, Tab};
    let window = s.windows.id_of(tx.window_key());
    let preview = s
        .magic_context(window)
        .held_memory(&project, id)
        .map(|memory| memory.content.clone());
    s.show_view_in(window, crate::views::place_key(TITLE));
    s.change_magic(window, |view, pages| {
        view.select(Destination::Project(project), pages);
        view.select_tab(Tab::Memories);
    });
    let held = &s.data.magic_context;
    s.windows.get_mut(window).magic.open(id, held);
    if preview.is_some() && s.magic_context(window).detail().is_some() {
        crate::ui::focus_when_shown(tx, "mc-close-memory");
    } else {
        crate::ui::focus_when_shown(tx, "mc-tab-Memories");
    }
    s.wake_for_poll();
}

/// Opens the memories of `project` on the Magic Context page of the window
/// `tx` runs in.
pub(crate) fn open_memories(s: &mut App, project: String, tx: &mut Tx) {
    open_project_tab(
        s,
        project,
        alfonso_core::magic_context::place::Tab::Memories,
        tx,
    );
}

pub(crate) fn open_dreamer(s: &mut App, project: String, tx: &mut Tx) {
    open_project_tab(
        s,
        project,
        alfonso_core::magic_context::place::Tab::Dreamer,
        tx,
    );
}

fn open_project_tab(
    s: &mut App,
    project: String,
    tab: alfonso_core::magic_context::place::Tab,
    tx: &mut Tx,
) {
    use alfonso_core::magic_context::place::{Destination, TITLE};
    let window = s.windows.id_of(tx.window_key());
    s.show_view_in(window, crate::views::place_key(TITLE));
    s.change_magic(window, |view, pages| {
        view.select(Destination::Project(project), pages);
        view.select_tab(tab);
    });
    crate::ui::focus_when_shown(tx, format!("mc-tab-{}", tab.words()));
    s.wake_for_poll();
}

/// A line of the opened run's detail, standing in under the run's start.
fn detail_line(child: El) -> El {
    col().w_full().min_w(0.).pl(S24).child(child)
}

/// A caption over a part of the opened run's detail, with how many rows
/// it has.
fn caption(s: &App, title: &str, count: usize) -> El {
    detail_line(
        styled(
            format!("{} · {count}", title.to_uppercase()),
            CAPTION,
            s.palette.ink_3,
        )
        .nowrap()
        .truncate(),
    )
    .pt(S6)
    .pb(S10)
}

fn memory_words<'a>(seen: Seen<'a>, project: &str, id: u64) -> &'a str {
    if let Some(memory) = seen.held_memory(project, id) {
        return &memory.content;
    }
    missing_memory_words(seen, id)
}

fn missing_memory_words(seen: Seen, id: u64) -> &'static str {
    if seen.held.run_memories.contains_key(&id) {
        "A memory that can't be read now"
    } else {
        "Reading…"
    }
}

fn changed_row(s: &InWindow, project: &str, id: u64) -> El {
    let seen = s.magic();
    let change = dreamer::change(seen.run_detail().unwrap(), id);
    let known = seen.held_memory(project, id).is_some();
    let target = dreamer::merge_target(change).map(|id| memory_words(seen, project, id));
    let words = dreamer::changed_words(change, memory_words(seen, project, id), target);
    let ink = if known {
        s.palette.ink
    } else {
        s.palette.ink_3
    };
    let line = styled(&words, BODY, ink).wrap();
    let line = if known {
        let project = project.to_owned();
        pressable(
            col()
                .key(line_key(seen, TabLine::Change(id)))
                .label(words)
                .role("button")
                .focusable(true)
                .cursor(Cursor::Pointer)
                .w_full()
                .min_w(0.)
                .hover_fill(s.palette.sheet_3)
                .child(line),
            move |s, tx| open_memory(s, project.clone(), id, tx),
        )
    } else {
        line
    };
    detail_line(line).pb(S12)
}

pub(super) fn details_key(at: usize) -> String {
    format!("mc-run-details-{at}")
}

fn not_applied(s: &InWindow, project: &str, at: usize) -> El {
    let seen = s.magic();
    let p = &s.palette;
    let dropped = &seen.run_detail().unwrap().dropped[at];
    let open = seen.view.tabs.run_reasons.contains(&at);
    let memory = dropped
        .memory_id
        .and_then(|id| seen.held_memory(project, id));
    let mut text = dreamer::not_applied_words(dropped, memory.map(|row| row.content.as_str()));
    let mut spans = Vec::new();
    if let Some(id) = dropped.memory_id
        && memory.is_none()
    {
        text.push_str(" · ");
        let start = text.len();
        text.push_str(missing_memory_words(seen, id));
        spans.push(Span {
            color: Some(p.ink_3),
            ..Span::new(start, text.len())
        });
    }
    let disclosure = (!dropped.reason.trim().is_empty()).then(|| {
        pressable(
            row()
                .key(details_key(at))
                .role("button")
                .label(spoken::about_text("Details", &text))
                .expanded(open)
                .focusable(true)
                .cursor(Cursor::Pointer)
                .child(styled("Details", LABEL, p.link_ink).nowrap()),
            move |s, tx| {
                let reasons = &mut s.windows.get_mut(tx.window_key()).magic.tabs.run_reasons;
                if !reasons.remove(&at) {
                    reasons.insert(at);
                }
            },
        )
    });
    detail_line(
        col()
            .w_full()
            .min_w(0.)
            .gap(S4)
            .child(
                row()
                    .w_full()
                    .min_w(0.)
                    .items_start()
                    .gap(S24)
                    .child(
                        styled(text, TEXT, p.ink_2)
                            .spans(spans)
                            .grow(1.)
                            .shrink()
                            .wrap(),
                    )
                    .children(disclosure),
            )
            .children(open.then(|| styled(&dropped.reason, META, p.ink_3).wrap())),
    )
    .pb(S16)
}

fn model_line(s: &App, models: &[String]) -> El {
    let mut words = "Model: ".to_owned();
    let muted = |start, end| Span {
        color: Some(s.palette.ink_3),
        ..Span::new(start, end)
    };
    let mut spans = vec![muted(0, words.len())];
    if models.is_empty() {
        words.push('—');
    }
    for (at, id) in models.iter().enumerate() {
        if at != 0 {
            words.push_str(", ");
        }
        if let Some(model) = s.data.model_names.get(id).and_then(Option::as_ref) {
            words.push_str(&model.name);
        } else {
            let start = words.len();
            words.push_str(id);
            spans.push(muted(start, words.len()));
        }
    }
    detail_line(styled(words, META, s.palette.ink_2).spans(spans).wrap()).pb(S12)
}

/// The end of the list of runs while older pages remain: the words while
/// one is read, or the button that reads one when reading on waits for a
/// press.
fn more_runs(s: &InWindow) -> El {
    let face = if s.magic().older_runs() == Some(MoreRuns::Offer) {
        button(s, MORE_RUNS, dreamer::SHOW_OLDER_RUNS, |s, tx| {
            s.windows.get_mut(tx.window_key()).magic.tabs.older = dreamer::OlderRuns::Pressed;
            s.wake_for_poll();
        })
    } else {
        styled(dreamer::READING_MORE_RUNS, TEXT, s.palette.ink_3)
    };
    col().w_full().min_w(0.).items_start().pt(S12).child(face)
}

pub(super) fn draw(s: &InWindow, line: TabLine) -> El {
    let seen = s.magic();
    let Some(project) = seen.project() else {
        return el();
    };
    let reading = || styled("Reading…", TEXT, s.palette.ink_3);
    let section = match line {
        TabLine::Tasks => tasks_heading(s),
        TabLine::TasksReading => reading().px(S10),
        TabLine::Task(at) => status(seen).map_or_else(el, |status| task_card(s, at, status)),
        TabLine::PastTask(at) => seen
            .past_tasks()
            .get(at)
            .map_or_else(el, |id| past_task_card(s, at, id)),
        TabLine::Runs => runs_heading(s),
        TabLine::RunsReading => reading(),
        TabLine::Run(at) => run(s, project, at),
        TabLine::Changed => caption(
            s,
            dreamer::CHANGED,
            seen.run_detail()
                .map_or(0, |detail| detail.changed_memory_ids.len()),
        ),
        TabLine::Change(id) => changed_row(s, project, id),
        TabLine::Dropped => caption(
            s,
            dreamer::NOT_APPLIED,
            seen.run_detail().map_or(0, |detail| detail.dropped.len()),
        ),
        TabLine::Reason(at) => not_applied(s, project, at),
        TabLine::Models => model_line(s, &seen.run_detail().unwrap().run.models),
        TabLine::MoreRuns => more_runs(s),
    };
    col().w_full().min_w(0.).child(section)
}

/// The Dreamer tab's controls in the order Tab reaches them: the link to
/// Settings and each task with its Run now in the list of tasks, then each
/// run and its detail in the list of runs, each with the list that scrolls
/// it into sight.
pub(super) fn controls(s: &InWindow, controls: &mut Vec<(String, Option<&'static str>)>) {
    let seen = s.magic();
    if is_idle(seen) {
        controls.push((OPEN_SETTINGS.into(), None));
        return;
    }
    let Some(project) = seen.project() else {
        return;
    };
    let (tasks, runs) = super::tab_lists(seen);
    for line in tasks {
        match line {
            TabLine::Tasks => controls.push((SETTINGS_LINK.into(), Some(TASK_LIST))),
            TabLine::Task(at) => {
                controls.push((task_key(at), Some(TASK_LIST)));
                if let Some((_, request)) = seen.task_action(at)
                    && available(s, Slot::Task(at), &request)
                {
                    controls.push((run_now_key(at), Some(TASK_LIST)));
                }
            }
            TabLine::PastTask(at) => controls.push((past_task_key(at), Some(TASK_LIST))),
            _ => {}
        }
    }
    for line in runs {
        match line {
            TabLine::Run(at) => {
                let run = RunRow::from(&seen.runs().unwrap().runs[at]);
                controls.push((run_key(run.id), Some(TAB_LIST)));
                if let Some((_, request)) = run.undo(project)
                    && available(s, Slot::Run(run.id), &request)
                {
                    controls.push((format!("mc-undo-run-{}", run.id), Some(TAB_LIST)));
                }
            }
            TabLine::Change(id) if seen.held_memory(project, id).is_some() => {
                controls.push((line_key(seen, line), Some(TAB_LIST)))
            }
            TabLine::Reason(at)
                if !seen.run_detail().unwrap().dropped[at]
                    .reason
                    .trim()
                    .is_empty() =>
            {
                controls.push((details_key(at), Some(TAB_LIST)))
            }
            TabLine::MoreRuns if seen.older_runs() == Some(MoreRuns::Offer) => {
                controls.push((MORE_RUNS.into(), Some(TAB_LIST)))
            }
            _ => {}
        }
    }
}
