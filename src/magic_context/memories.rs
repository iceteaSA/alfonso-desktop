use std::rc::Rc;

use alfonso_core::{
    magic_context::{
        READ_FAILED,
        cards::{self, ListRow, Part},
        category_words, changed,
        dispatch::{Control, MEMORY_CHANGED},
        memories::{
            self as rules, ACTIONS_NOTE, ANY_CATEGORY, DETAIL_FACTS, DETAIL_FIELDS, HISTORY, Input,
            KindCount, PICK_LIMIT_HINT, Platform, RowStep, SEARCH as SEARCH_WORDS, StatusFilter,
            WORDS_NOTE,
        },
        panes::unknown_memories_words,
        place::{Action, Destination, LINE_KIND, Sight, WorkspaceLine},
        writer_words,
    },
    wire::{
        commands::{AppPreviewRequest, Commands, Subject},
        memories::Memory,
    },
};
use rune::{
    Align, Color, Cursor, El, GrowthSpec, Key, KeyEvent, Mods, ScrollFade, ScrollSpec, TextEdit,
    TextStyle, Tx, auto_grow, col, el, row, text_input,
};
use rune_kit::ScrollBar as _;

use crate::{
    icons, menu,
    shown::Shown,
    state::{
        App,
        magic_context::{Draft, Line, Seen, Slot},
    },
    ui::{MEDIUM, REGULAR, SEMIBOLD, icon, label, picker, pressable},
};

use super::home::project_name;
use super::{
    bind_command, bound_command, button, command, detail_command, goes_again, mods, ready_control,
    selector, waits_for, waits_line, words,
};
use crate::state::InWindow;
use crate::ui::action::{self, Size, Weight};
use crate::ui::scale::{
    BODY, CONTROL_CHIP, CONTROL_LARGE, CONTROL_REGULAR, CONTROL_SMALL, HEADING, LABEL, META,
    RADIUS_CARD, RADIUS_CHIP, RADIUS_CONTROL, S2, S4, S6, S8, S10, S12, S16, S24, TEXT, TITLE,
};

pub(super) const SEARCH: &str = "mc-search";
pub(super) const STATUS: &str = "mc-memory-status";
pub(super) const CATEGORY: &str = "mc-category";
pub(super) const EDIT_CATEGORY: &str = "mc-edit-category";
pub(super) const LIST: &str = "mc-memories";
const DETAIL: &str = "mc-detail";
/// What a screen reader calls the status filter and its menu.
const STATUS_NAME: &str = "Memory status";
/// The room between the list's sides and its filters and kinds' headings.
const GUTTER: f32 = S16;
/// The room above the first thing in the list's column and in the memory's
/// column beside it, so the search box and the memory's title line up.
const COLUMN_TOP: f32 = 18.;
/// The room under the filters, which with a heading's own room above its
/// control stands the first kind's name 45 points under the filters' middle.
const FILTERS_BELOW: f32 = 11.;
/// Space between the editable fields' divider and the read-only facts.
const FACTS_ABOVE: f32 = 15.;
/// How far each memory in the list steps down from the one above it: room
/// for two lines of its words and the line of its mark, date and importance.
const PREVIEW_PITCH: f32 = 90.;
/// The most lines of a memory's words its place in the list shows.
const PREVIEW_LINES: usize = 2;
/// The room inside a memory's place in the list before its words, which
/// with the list's side margin (`S8`) stands them 22 points in.
const PREVIEW_PAD: f32 = 14.;
/// The bar along the opened memory's place in the list: its width, how far
/// below the place's top it starts, and how long it runs.
const OPENED_BAR: [f32; 3] = [3., 12., 64.];
/// The bar beside a memory's importance in the list, and the room its
/// number takes after it, so the bars of every row line up.
const SCORE_BAR: [f32; 2] = [40., 4.];
const SCORE_NUMBER: f32 = 26.;
/// A card's room inside its edge, across and down.
const CARD_PAD: [f32; 2] = [16., 14.];
/// The bar under a card that shows how much its memory matters.
const BAR: [f32; 2] = [32., 4.];
/// The widest the opened memory's fields stand; a wider column centres them.
const EDITOR_MOST: f32 = 648.;
/// The least room between the opened memory's fields and its column's sides.
const EDITOR_MARGIN: f32 = 22.;
/// The room inside the edge of the field the memory's words are typed in,
/// across, which with the edge stands the words 12 points in.
const FIELD_INSET: f32 = 11.;
/// The room inside the importance field's edge before its number, which
/// with the edge stands it where the category picker beside it stands its
/// words.
const NUMBER_INSET: f32 = 9.;
/// The least height of the box of the memory's words inside its insets.
const SAYS_LEAST: f32 = 94.;
/// The width of the importance field, and of the status filter.
const IMPORTANCE_WIDTH: f32 = 96.;
const STATUS_WIDTH: f32 = IMPORTANCE_WIDTH;
/// The cross on the button that closes the opened memory.
const CLOSE_ICON: f32 = 16.;
const SAYS: &str = "mc-says";
const IMPORTANCE: &str = "mc-importance";
const CLOSE: &str = "mc-close-memory";
const CLEAR: &str = "mc-bulk-clear";
/// The line under a project's categories that opens its workspace's page.
const WORKSPACE: &str = "mc-workspace-memories";
/// Save and Undo changes under the opened memory's fields.
const SAVE_EDIT: &str = "mc-save";
const UNDO_EDIT: &str = "mc-undo-edit";
/// The newer text of a memory somebody else changed, in its scrolling box,
/// and the button that puts it into the field.
const NEWER: &str = "mc-newer-text";
const USE_NEWER: &str = "mc-use-newer";
/// The links to what an open change was made to, where a button waits for
/// it: Save, an Undo in the history, the buttons under it, and the pick
/// bar's.
const SHOW_SAVE: &str = "mc-show-open-save";
const SHOW_UNDO: &str = "mc-show-open-undo";
const SHOW_ACTION: &str = "mc-show-open-action";
const SHOW_PICKS: &str = "mc-show-open-picks";
/// The control that shows or hides the opened memory's earlier revisions.
const HISTORY_TOGGLE: &str = "mc-history-toggle";

fn row_key(id: u64) -> String {
    format!("mc-memory-{id}")
}

fn category_key(category: &str) -> String {
    format!("mc-category-{category}")
}

fn action_key(part: &str, action: Action) -> String {
    format!("mc-{part}-{}", action.words())
}

/// The list's search box over its whole width, and under it the kinds and
/// statuses to show: two pickers side by side, the kinds' taking the room
/// the statuses' leaves.
fn tools(s: &InWindow) -> El {
    let p = &s.palette;
    let window = s.id();
    let held = s.magic();
    let key = held.view.memories.key();
    // Drawn as the Flows place draws its search box, at the height of the
    // regular fields under it, so the filters line up.
    let search = row()
        .w_full()
        .min_w(0.)
        .gap(S6)
        .items_center()
        .h(CONTROL_REGULAR)
        .px(S10)
        .radius(RADIUS_CONTROL)
        .fill(p.sheet)
        .border(1., p.control_rule)
        .border_layout()
        .child(icon(&icons::SEARCH, 14., p.ink_3))
        .child(
            text_input(&held.view.search, TEXT)
                .key(SEARCH)
                .label(SEARCH_WORDS)
                .single_line()
                .min_w(0.)
                .grow(1.)
                .shrink()
                .placeholder(SEARCH_WORDS, p.ink_3)
                .color(p.ink)
                .caret(p.ink, p.text_selection)
                .on_edit(move |s: &mut App| &mut s.windows.get_mut(window).magic.search),
        );
    let category = key
        .category
        .as_deref()
        .map(category_words)
        .unwrap_or_else(|| ANY_CATEGORY.into());
    col().w_full().min_w(0.).gap(S12).child(search).child(
        row()
            .w_full()
            .min_w(0.)
            .gap(S10)
            .items_start()
            .child(
                regular_field(selector(s, CATEGORY, &category, "Category"))
                    .w(0.)
                    .grow(1.),
            )
            .child(status_picker(s, key.status)),
    )
}

/// The app's shared picker face at the height of a regular field: the
/// room above and below its words gives way, so one line of words stands
/// in a regular field's height, and a name that wraps still makes it taller.
pub(super) fn regular_field(face: El) -> El {
    face.py(S2).min_h(CONTROL_REGULAR)
}

/// The status filter: the app's shared picker showing the status the list
/// shows, opening the short menu of the three under it.
fn status_picker(s: &InWindow, status: StatusFilter) -> El {
    let open = s
        .window()
        .menu
        .as_ref()
        .is_some_and(|menu| menu.anchored_to(STATUS));
    let face = picker::button(
        s,
        STATUS.into(),
        status.words(),
        None,
        format!("{STATUS_NAME}, {}", status.words()),
        open,
        open_statuses,
    );
    regular_field(menu::trigger(face, open))
        .w(STATUS_WIDTH)
        .min_w(0.)
        .shrink()
}

/// The current status starts checked and focused for keyboard navigation.
/// Changing it keeps the selected kind.
fn open_statuses(s: &mut App, tx: &mut Tx) {
    let shown = s.windows.get(tx.window_key()).magic.memories.key().status;
    let items = StatusFilter::ALL
        .into_iter()
        .map(|status| {
            menu::Item::action(status.words(), move |s: &mut App, tx: &mut Tx| {
                let key = s.windows.get(tx.window_key()).magic.memories.key();
                if key.status != status {
                    let category = key.category.clone();
                    s.change_magic(tx.window_key(), |view, pages| {
                        view.filter(status, category, pages)
                    });
                }
            })
        })
        .collect();
    menu::Opened::new(STATUS.into(), STATUS_NAME, items)
        .checked(StatusFilter::ALL.iter().position(|&status| status == shown))
        .highlight_checked()
        .show(s, tx);
}

/// The list's lines as the rows it draws: one memory to a row, so each
/// line is a row of its own.
fn card_rows(lines: &[Line]) -> Vec<ListRow> {
    cards::rows(
        lines.iter().map(|line| match line {
            Line::Category(..) => Part::Heading,
            Line::Memory(..) => Part::Card,
            Line::Reading(..) | Line::More(..) => Part::More,
        }),
        1,
    )
}

/// The key of the drawn row holding the line keyed `key`.
fn slot_key(key: &str) -> String {
    format!("slot-{key}")
}

/// Scrolls the list to the row holding the control `key`.
pub(super) fn reveal(tx: &mut Tx, key: String) {
    tx.scroll_into_view_in(LIST, slot_key(&key));
}

fn bulk(s: &InWindow) -> Option<El> {
    let held = s.magic();
    let bar = held.bulk_bar()?;
    let subject = held.view.destination.subject();
    // It takes the width of its words. One that grew would count as no width at
    // all when the bar decides what fits on a line, so nothing would ever wrap.
    let words = row()
        .min_w(0.)
        .shrink()
        .gap(S6)
        .items_center()
        .child(
            label(bar.count_words(), 12., SEMIBOLD, s.palette.ink)
                .nowrap()
                .key("mc-pick-count"),
        )
        .child(
            label(
                bar.notice.unwrap_or(PICK_LIMIT_HINT),
                11.,
                REGULAR,
                s.palette.ink_3,
            )
            .key("mc-pick-words")
            .min_w(0.)
            .shrink()
            .wrap(),
        );
    let buttons = row().min_w(0.).flex_wrap().gap(S6).items_center().children(
        bulk_actions(s, bar.actions, bar.ids)
            .into_iter()
            .map(|action| {
                if action == Action::Clear {
                    button(s, CLEAR, action.words(), |s, tx| {
                        s.change_magic(tx.window_key(), |view, pages| {
                            view.memories.clear_pick(pages)
                        })
                    })
                } else {
                    command(
                        s,
                        Slot::Bulk,
                        &action_key("bulk", action),
                        action.words(),
                        bulk_request(&subject, action, bar.ids),
                        None,
                    )
                }
            }),
    );
    Some(
        // The buttons stand after the words, or under them where one line
        // hasn't room for both.
        row()
            .key("mc-selection")
            .flex_wrap()
            .justify_between()
            .gap(S6)
            .px(S8)
            .py(5.)
            .radius(7.)
            .fill(s.palette.sheet_2)
            .min_w(0.)
            .items_center()
            .w_full()
            .child(words)
            .child(buttons)
            .children(bulk_waits(s).map(|ids| {
                waits_line(s, SHOW_PICKS, false, move |s, tx| {
                    let ids = ids.clone();
                    s.change_magic(tx.window_key(), |view, pages| {
                        view.memories.pick_again(&ids, pages)
                    });
                    s.wake_for_poll();
                })
            })),
    )
}

fn bulk_request(subject: &Subject, action: Action, ids: &[u64]) -> Option<AppPreviewRequest> {
    super::source::bulk_action(action)?
        .preview(subject, ids)
        .ok()
}

/// The pick bar's buttons: those that fit the picked memories, and Archive
/// also while an archive of just these is still open, which may have made
/// them unfit for a new one.
fn bulk_actions(s: &InWindow, fit: &[Action], ids: &[u64]) -> Vec<Action> {
    let subject = s.magic().view.destination.subject();
    let open = !fit.is_empty()
        && !fit.contains(&Action::Archive)
        && bulk_request(&subject, Action::Archive, ids)
            .is_some_and(|params| goes_again(s, Slot::Bulk, &params));
    let open = open.then_some(Action::Archive);
    open.into_iter().chain(fit.iter().copied()).collect()
}

/// The memories of an earlier change the pick bar's buttons wait for, when
/// they are others than those picked now.
fn bulk_waits(s: &InWindow) -> Option<Vec<u64>> {
    let held = s.magic();
    let bar = held.bulk_bar()?;
    let subject = held.view.destination.subject();
    let buttons: Vec<_> = [Action::Archive, Action::Delete]
        .into_iter()
        .filter_map(|action| bulk_request(&subject, action, bar.ids))
        .collect();
    waits_for(s, Slot::Bulk, &buttons)
}

pub(super) fn list(s: &InWindow, filters: bool) -> El {
    let window = s.id();
    let p = &s.palette;
    let held = s.magic();
    let lines = Rc::new(held.lines());
    let rows = Rc::new(card_rows(&lines));
    let (keys, sight) = (lines.clone(), rows);
    let has_importance = held.view.memories.has_importance(
        &held.held.pages,
        held.categories()
            .map(|(category, _)| category)
            .filter(|&category| !held.view.closed.contains(category)),
    );
    let no_rows = if held.project_unknown() {
        held.project()
            .map(|id| unknown_memories_words(project_name(s, id), None))
    } else {
        lines
            .is_empty()
            .then(|| held.without_lines())
            .flatten()
            .map(str::to_owned)
    };
    let no_rows = no_rows.map(|words| {
        rune::text(words)
            .font(TEXT)
            .color(p.ink_3)
            .wrap()
            .min_w(0.)
            .px(GUTTER)
            .pt(S16)
    });
    // What the last bulk run did shows in every window that lists its
    // owner; its notice stands alone only where no pick bar shows one.
    let owner = &held.view.memories.key().owner;
    let mut head: Vec<El> = filters.then(|| tools(s)).into_iter().collect();
    head.extend(bulk(s));
    head.extend(held.held.pages.bulk_facts(owner).iter().map(|fact| {
        styled(format!("{} · {}", fact.label, fact.text), META, p.ink_3)
            .min_w(0.)
            .truncate()
    }));
    head.extend(
        (held.bulk_bar().is_none())
            .then(|| held.held.pages.bulk_notice(owner))
            .flatten()
            .map(|note| styled(note, META, p.ink_3)),
    );
    // The list's column draws its own ground; the filters, the pick bar and
    // the memories all stand on it.
    let head = (!head.is_empty()).then(|| {
        col()
            .w_full()
            .min_w(0.)
            .px(GUTTER)
            .pt(if filters { COLUMN_TOP } else { 0. })
            .pb(FILTERS_BELOW)
            .gap(S10)
            .children(head)
    });
    col()
        .grow(1.)
        .min_h(0.)
        .min_w(0.)
        .w_full()
        .children(head)
        .children(no_rows)
        .child(
            col()
                .key(LIST)
                .grow(1.)
                .w_full()
                .min_h(0.)
                .min_w(0.)
                .role("list")
                .label("Memories")
                .scroll(ScrollSpec::default())
                .child(
                    col()
                        .w_full()
                        .growth(GrowthSpec::default())
                        .virtual_rows(
                            lines.len(),
                            PREVIEW_PITCH,
                            move |_: &App, at| slot_key(&line_key(&keys[at])).into(),
                            move |s: &App, at| {
                                // Keep the focusable memories under the
                                // list's key. Rune builds the rows in
                                // sight later, handing each the app.
                                let s = &InWindow::new(s, window);
                                list_row(s, &lines, at, has_importance)
                            },
                        )
                        .virtual_rows_version((
                            Shown::version(&s.data.magic_context),
                            Shown::version(&s.window().magic),
                            s.model.now,
                        ))
                        .virtual_overscan(0., 0.)
                        .on_visible_rows(move |s: &mut App, range| {
                            let range = cards::lines_in(&sight, range);
                            let moved = s.windows.find(window).is_some_and(|state| {
                                let seen = Seen {
                                    held: &s.data.magic_context,
                                    view: &state.magic,
                                };
                                seen.view.memory_sight != range
                                    && (!range.is_empty() || !seen.lines().is_empty())
                            });
                            if moved {
                                Shown::quiet(&mut s.windows.get_mut(window).magic).memory_sight =
                                    range;
                                s.wake_for_poll();
                            }
                            false
                        }),
                )
                .children(
                    held.workspace_line(s.data.projects.registry.as_ref())
                        .map(|line| workspace_row(s, line)),
                ),
        )
}

/// The way from a project's memories to those of its workspace, at the end
/// of what the list scrolls, so it never covers a memory.
fn workspace_row(s: &InWindow, line: WorkspaceLine) -> El {
    let p = &s.palette;
    let id = line.id.to_owned();
    let control = row()
        .key(WORKSPACE)
        .role("button")
        .label(line.spoken)
        .focusable(true)
        .cursor(Cursor::Pointer)
        .w_full()
        .min_w(0.)
        .h(CONTROL_LARGE)
        .px(S8)
        .gap(S8)
        .items_center()
        .radius(RADIUS_CONTROL)
        .hover_fill(p.sheet_3)
        .child(
            row()
                .grow(1.)
                .min_w(0.)
                .shrink()
                .gap(S4)
                .child(styled(line.name, BODY, p.ink).min_w(0.).shrink().truncate())
                .child(styled(LINE_KIND, BODY, p.ink)),
        )
        .child(styled(line.count, TEXT, p.ink_3))
        .child(icon(&icons::CHEVRON_RIGHT, 13., p.ink_3).a11y_hidden());
    col()
        .key(slot_key(WORKSPACE))
        .w_full()
        .min_w(0.)
        .px(S8)
        .pt(S8)
        .pb(S24)
        .child(pressable(control, move |s, tx| {
            let id = id.clone();
            s.change_magic(tx.window_key(), |view, pages| {
                view.select(Destination::Workspace(id), pages)
            });
            // The line goes with the project's page, so the keyboard moves
            // to the new page's title, as after a choice in its menu.
            crate::ui::focus_when_shown(tx, super::place::CHOOSE);
            s.wake_for_poll();
        }))
}

/// One line of words in a type style from the scale.
pub(super) fn styled(words: impl Into<String>, style: TextStyle, color: Color) -> El {
    rune::text(words.into()).font(style).color(color).nowrap()
}

fn line_key(line: &Line) -> String {
    match line {
        Line::Category(category, _) => category_key(category),
        Line::Memory(_, _, id) => row_key(*id),
        Line::Reading(category) => format!("mc-reading-{category}"),
        Line::More(category, _) => format!("mc-more-{category}"),
    }
}

/// The row of the list's line `at`: a kind's heading, a memory or a kind's
/// "more" line.
fn list_row(s: &InWindow, lines: &[Line], at: usize, has_importance: bool) -> El {
    let Some(line) = lines.get(at) else {
        return el();
    };
    let inner = match line {
        Line::Category(category, count) => heading(s, category, *count),
        Line::Reading(_) => quiet_line(s, "Reading…".into()),
        Line::More(_, count) => quiet_line(s, count.more_words()),
        Line::Memory(..) => preview(s, lines, at, has_importance),
    };
    col()
        .w_full()
        .min_w(0.)
        .pb(if at + 1 == lines.len() { S24 } else { 0. })
        .child(inner)
}

/// A line of small words in the list, set in as far as the memories' words.
fn quiet_line(s: &App, words: String) -> El {
    row()
        .w_full()
        .min_w(0.)
        .items_center()
        .px(S8 + PREVIEW_PAD)
        .pt(S10)
        .child(styled(words, META, s.palette.ink_3).min_w(0.).truncate())
}

/// A kind's heading, which folds and unfolds its memories.
fn heading(s: &InWindow, category: &str, count: KindCount) -> El {
    let p = &s.palette;
    let held = s.magic();
    let open = !held.view.closed.contains(category);
    let name = category_words(category);
    let category = category.to_owned();
    let notice = held
        .page(Some(&category))
        .is_some_and(|page| page.failure().is_some());
    let control = row()
        .key(category_key(&category))
        .label(name.clone())
        .role("button")
        .expanded(open)
        .focusable(true)
        .cursor(Cursor::Pointer)
        .h(CONTROL_SMALL)
        .min_w(0.)
        .gap(S8)
        .items_center()
        .child(icon(
            if open {
                &icons::CHEVRON_DOWN
            } else {
                &icons::CHEVRON_RIGHT
            },
            13.,
            p.ink_3,
        ))
        .child(styled(name, TITLE, p.ink).min_w(0.).shrink().truncate())
        .child(styled(count.words(), TEXT, p.ink_3))
        .children(notice.then(|| {
            styled(READ_FAILED, META, p.ink_3)
                .min_w(0.)
                .shrink()
                .truncate()
        }));
    // The heading's words stand 20 points under the row above, and the
    // first memory under it 10 points under its control.
    col()
        .w_full()
        .min_w(0.)
        .px(GUTTER)
        .pt(S8)
        .pb(S10)
        .child(crate::ui::pressable(control, move |s, tx| {
            let view = &mut s.windows.get_mut(tx.window_key()).magic;
            if !view.closed.remove(&category) {
                view.closed.insert(category.clone());
            }
            s.wake_for_poll();
        }))
}

/// The list's line `at`, a memory, as a preview: up to two lines of its
/// words, and under them its mark, when it last changed and how much it
/// matters (when any memory listed has an importance). The opened memory
/// stands on the picked wash with a bar along its start; a hairline parts
/// two other memories one under the other.
fn preview(s: &InWindow, lines: &[Line], at: usize, has_importance: bool) -> El {
    let p = &s.palette;
    let held = s.magic();
    let Some(Line::Memory(category, place, id)) = lines.get(at) else {
        return el();
    };
    let Some((_, model)) = held.page(Some(category)).and_then(|page| {
        page.near(
            &Sight {
                visible: *place..*place + 1,
                padding: 0,
            },
            rules::ListLayout::Place,
        )?
        .next()
    }) else {
        return el();
    };
    let id = *id;
    let open_id = held.view.open_id();
    let selected = held.view.memories.picked().contains(&id);
    let opened = open_id == Some(id);
    let unsaved = held.view.holds_unsaved(id);
    let mut bits = String::new();
    for (there, bit) in [
        (selected, "picked"),
        (opened, "opened"),
        (unsaved, rules::NOT_SAVED),
    ] {
        if there {
            bits += ", ";
            bits += bit;
        }
    }
    let parted = !opened
        && at
            .checked_sub(1)
            .and_then(|before| lines.get(before))
            .is_some_and(
                |before| matches!(before, Line::Memory(_, _, above) if open_id != Some(*above)),
            );
    let lead = held.bulk_bar().map(|_| picked_mark(s, selected).mt(S2));
    let style = if opened {
        TextStyle {
            weight: MEDIUM,
            ..BODY
        }
    } else {
        BODY
    };
    let words = row()
        .w_full()
        .min_w(0.)
        .gap(S10)
        .items_start()
        .children(lead)
        .child(
            rune::text(model.words)
                .font(style)
                .color(p.ink)
                .wrap()
                .wrap_anywhere()
                .max_lines(PREVIEW_LINES)
                .grow(1.)
                .shrink()
                .min_w(0.),
        )
        .children(unsaved.then(|| crate::panes::settings::review::dot(p).mt(S6)));
    let foot = row()
        .w_full()
        .min_w(0.)
        .h(CONTROL_CHIP)
        .gap(S12)
        .items_center()
        .children(model.mark.map(|one| mark_chip(s, one)))
        .child(
            styled(date(s, Some(model.changed_at)), META, p.ink_3)
                .min_w(0.)
                .shrink()
                .truncate(),
        )
        .child(el().grow(1.))
        .children(has_importance.then(|| score(s, model.importance)));
    let control = col()
        .key(row_key(id))
        .role("button")
        .label(format!("{}{bits}", model.words))
        .focusable(true)
        .cursor(Cursor::Pointer)
        .w_full()
        .min_w(0.)
        .h(PREVIEW_PITCH - S2)
        .px(PREVIEW_PAD)
        .py(S12)
        .justify_between()
        .radius(RADIUS_CARD)
        .child(words)
        .child(foot)
        .children(opened.then(|| {
            el().absolute(0., OPENED_BAR[1])
                .size(OPENED_BAR[0], OPENED_BAR[2])
                .radius(1.)
                .fill(p.picked_rule_strong)
                .a11y_hidden()
        }));
    let control = if opened {
        control.fill(p.picked_wash)
    } else {
        control
    };
    let control = if held.view.scene_focus && held.view.row_focus == Some(id) {
        control.autofocus()
    } else {
        control
    };
    let control = control
        .on_press(move |s: &mut App, tx: &mut Tx| {
            let keys = if tx.press_point().is_some() {
                mods(tx.mods())
            } else {
                Default::default()
            };
            if let Some(step) = rules::row_step(Platform::current(), Input::Click, keys) {
                pick(s, id, step, tx);
            }
        })
        .on_key(move |s, ev, tx| row_key_press(s, id, ev, tx));
    col()
        .w_full()
        .min_w(0.)
        .h(PREVIEW_PITCH)
        .children(parted.then(|| {
            row()
                .absolute(0., 0.)
                .w_full()
                .h(1.)
                .px(S8 + PREVIEW_PAD)
                .a11y_hidden()
                .child(el().grow(1.).h_full().fill(p.rule))
        }))
        .child(col().w_full().min_w(0.).px(S8).child(control))
}

/// A memory's mark in the list, as a chip: its icon and its word.
fn mark_chip(s: &App, mark: rules::Mark) -> El {
    let p = &s.palette;
    let (glyph, ink, style) = match mark {
        rules::Mark::Safety => (
            &icons::SHIELD_ALERT,
            p.danger,
            TextStyle {
                weight: MEDIUM,
                ..META
            },
        ),
        rules::Mark::Permanent => (&icons::PIN, p.ink_2, META),
    };
    row()
        .min_w(0.)
        .shrink()
        .h(CONTROL_CHIP)
        .gap(S6)
        .px(S8)
        .items_center()
        .radius(RADIUS_CHIP)
        .fill(p.sheet_3)
        .child(icon(glyph, 12., ink).a11y_hidden())
        .child(
            styled(mark.words(), style, ink)
                .min_w(0.)
                .shrink()
                .truncate(),
        )
}

/// How much a memory matters, at the end of its row in the list: a short
/// bar filled to its importance out of 100 and the number after it; a dash
/// alone when it has none.
fn score(s: &App, value: Option<i64>) -> El {
    let p = &s.palette;
    let (style, ink, fill) = if rules::emphasized_importance(value) {
        (LABEL, p.ink, p.ink_2)
    } else {
        (TEXT, p.ink_3, p.ink_4)
    };
    let text = value.map_or_else(|| "—".into(), |n| n.to_string());
    row()
        .items_center()
        .children(value.map(|value| {
            let share = value.clamp(0, 100) as f32 / 100.;
            row()
                .size(SCORE_BAR[0], SCORE_BAR[1])
                .radius(SCORE_BAR[1] / 2.)
                .fill(p.sheet_2)
                .a11y_hidden()
                .child(
                    el().size(SCORE_BAR[0] * share, SCORE_BAR[1])
                        .radius(SCORE_BAR[1] / 2.)
                        .fill(fill),
                )
        }))
        .child(styled(text, style, ink).w(SCORE_NUMBER).align(Align::End))
}

/// A memory's card as a Memories pane in a group draws it: its words, and
/// under them how much it matters (when any memory listed has an
/// importance), its mark and when it last changed, white on the list's grey
/// ground. `lead` stands before the words, such as a pick box; `ringed`
/// draws the card's edge in the picked colour. The caller makes it a
/// control.
pub(super) fn card_face(
    s: &App,
    model: &rules::Row,
    has_importance: bool,
    lead: Option<El>,
    ringed: bool,
) -> El {
    let p = &s.palette;
    let foot = row()
        .w_full()
        .min_w(0.)
        .gap(S12)
        .items_center()
        .children(has_importance.then(|| importance(s, model.importance)))
        .children(model.mark.map(|one| mark(s, one)))
        .child(el().grow(1.))
        .child(label(
            date(s, Some(model.changed_at)),
            11.,
            REGULAR,
            p.ink_3,
        ));
    col()
        .min_w(0.)
        // The edge below takes one point of the card's room.
        .px(CARD_PAD[0] - 1.)
        .py(CARD_PAD[1] - 1.)
        .gap(S12)
        // Cards side by side take the taller one's height; the line under
        // the words keeps to the bottom so both rows of facts line up.
        .justify_between()
        .radius(12.)
        .fill(p.sheet)
        // Every card keeps the edge, in its own colour at rest, so ringing
        // one moves nothing.
        .border(1., if ringed { p.picked_rule } else { p.sheet })
        .border_layout()
        .shadow(1., 3., p.shadow.alpha(0.07))
        .child(
            row()
                .w_full()
                .min_w(0.)
                .gap(S10)
                .items_start()
                .children(lead)
                .child(
                    words(model.words, 13., REGULAR, p.ink)
                        .font(TextStyle::new(13., REGULAR).lh(20.))
                        .wrap()
                        .wrap_anywhere()
                        .max_lines(model.max_lines)
                        .grow(1.)
                        .shrink()
                        .min_w(0.),
                ),
        )
        .child(foot)
}

/// How much a memory matters: a short bar filled to its importance out of
/// 100, and the number beside it; a dash alone when it has none.
fn importance(s: &App, value: Option<i64>) -> El {
    let p = &s.palette;
    let (weight, ink, fill) = if rules::emphasized_importance(value) {
        (MEDIUM, p.ink, p.ink_2)
    } else {
        (REGULAR, p.ink_3, p.ink_4)
    };
    let text = value.map_or_else(|| "—".into(), |n| n.to_string());
    row()
        .gap(S6)
        .items_center()
        .children(value.map(|value| {
            let share = value.clamp(0, 100) as f32 / 100.;
            row()
                .size(BAR[0], BAR[1])
                .radius(BAR[1] / 2.)
                .fill(p.sheet_2)
                .a11y_hidden()
                .child(
                    el().size(BAR[0] * share, BAR[1])
                        .radius(BAR[1] / 2.)
                        .fill(fill),
                )
        }))
        .child(label(text, 11., weight, ink))
}

fn picked_mark(s: &App, selected: bool) -> El {
    let p = &s.palette;
    el().size(14., 14.)
        .a11y_hidden()
        .child(icon(
            &icons::SQUARE,
            14.,
            if selected { p.ink } else { p.ink_4 },
        ))
        .children(selected.then(|| icon(&icons::CHECK, 10., p.ink).absolute(2., 2.)))
}

fn mark(s: &App, mark: rules::Mark) -> El {
    let p = &s.palette;
    let (icon_kind, ink, weight) = match mark {
        rules::Mark::Safety => (&icons::SHIELD_ALERT, p.danger, MEDIUM),
        rules::Mark::Permanent => (&icons::PIN, p.ink_2, REGULAR),
    };
    row()
        .min_w(0.)
        .shrink()
        .gap(S4)
        .items_center()
        .child(icon(icon_kind, 12., ink).a11y_hidden())
        .child(
            label(mark.words(), 11., weight, ink)
                .min_w(0.)
                .shrink()
                .truncate(),
        )
}

fn pick(s: &mut App, id: u64, step: RowStep, tx: &mut Tx) {
    let window = s.windows.id_of(tx.window_key());
    let lines = s.magic_context(window).lines();
    let rows = card_rows(&lines);
    let order: Vec<_> = lines
        .iter()
        .filter_map(|line| match line {
            Line::Memory(_, _, id) => Some(*id),
            _ => None,
        })
        .collect();
    let mut focus = id;
    match step {
        RowStep::Open => {
            let held = &s.data.magic_context;
            let view = &mut s.windows.get_mut(window).magic;
            view.open(id, held);
            view.range_from = Some(id);
        }
        RowStep::Toggle => s.change_magic(window, |view, pages| {
            view.memories.toggle_pick(id, pages);
            view.range_from = Some(id);
        }),
        RowStep::ExtendTo => s.change_magic(window, |view, pages| {
            let from = view.range_from.unwrap_or(id);
            view.memories.extend_pick(&order, from, id, pages);
        }),
        RowStep::Move { arrow, extend } => {
            let at = lines
                .iter()
                .position(|line| matches!(line, Line::Memory(_, _, row) if *row == id));
            // The order the pick follows is the list's reading order, down
            // one memory at a time.
            if let Some(Line::Memory(_, _, next)) =
                cards::step(&rows, at, arrow).map(|to| &lines[to])
            {
                focus = *next;
                if extend {
                    s.change_magic(window, |view, pages| {
                        let from = *view.range_from.get_or_insert(id);
                        view.memories.extend_pick(&order, from, focus, pages);
                    });
                } else {
                    s.windows.get_mut(window).magic.range_from = Some(focus);
                }
            }
        }
    }
    s.windows.get_mut(window).magic.row_focus = Some(focus);
    let key = row_key(focus);
    tx.scroll_into_view_in(LIST, slot_key(&key));
    crate::ui::focus_when_shown(tx, key);
    s.wake_for_poll();
}

fn row_key_press(s: &mut App, id: u64, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let input = match &ev.key {
        Key::Enter => Input::Return,
        Key::Escape => {
            let window = tx.window_key();
            if ev.mods == Mods::default() && s.windows.get(window).magic.open_id().is_some() {
                s.windows.get_mut(window).magic.close();
                return true;
            }
            return false;
        }
        Key::Up => Input::Up,
        Key::Down => Input::Down,
        Key::Left => Input::Left,
        Key::Right => Input::Right,
        Key::Text(text) if text == " " => Input::Space,
        _ => return false,
    };
    let Some(step) = rules::row_step(Platform::current(), input, mods(ev.mods)) else {
        return false;
    };
    if matches!(step, RowStep::Move { .. }) || !tx.key_repeat() {
        pick(s, id, step, tx);
    }
    true
}

pub(super) fn date(s: &App, when: Option<i64>) -> String {
    let Some(when) = when else {
        return "—".into();
    };
    let min = s.model.now.saturating_sub(when) / 60_000;
    match min {
        0 => "Just now".into(),
        1..60 => format!("{min} min ago"),
        60..1440 => format!("{} h ago", min / 60),
        1440..2880 => "Yesterday".into(),
        _ => s
            .zone()
            .at(when)
            .map_or_else(|| "—".into(), |at| at.format("%-d %b").to_string()),
    }
}

/// The opened memory's facts, two to a row: each one's name over its value.
fn facts(s: &App, memory: &Memory) -> El {
    let status = match memory.status.as_str() {
        "active" => "Live",
        "archived" => "Archived",
        "permanent" => "Permanent",
        _ => "—",
    };
    let author = match memory.source.kind.as_deref() {
        Some("historian") => Some("Chat summary"),
        Some("agent") => Some("Fonso"),
        Some("person") => Some("You"),
        Some("dreamer") => Some("Dreamer"),
        _ => None,
    };
    let from = author.map_or_else(
        || "—".into(),
        |author| format!("{author} · {}", date(s, Some(memory.created_at))),
    );
    let amounts = rules::seen_used_times(memory.seen_count, memory.retrieval_count);
    let seen = format!(
        "{} · {}",
        date(s, Some(memory.first_seen_at)),
        date(s, Some(memory.last_seen_at))
    );
    let p = &s.palette;
    let mut cells = DETAIL_FACTS
        .into_iter()
        .zip([status, &from, &amounts, &seen])
        .map(|(name, value)| {
            col()
                .w(0.)
                .grow(1.)
                .min_w(0.)
                .gap(S2)
                .child(styled(name, META, p.ink_3).min_w(0.).truncate())
                .child(styled(value, FACT, p.ink).min_w(0.).truncate())
        });
    let rows = std::iter::from_fn(|| {
        let first = cells.next()?;
        Some(
            row()
                .w_full()
                .min_w(0.)
                .gap(S6)
                .child(first)
                .child(cells.next().unwrap_or_else(|| el().w(0.).grow(1.))),
        )
    });
    col()
        .w_full()
        .min_w(0.)
        .gap(S12)
        .children(rows.collect::<Vec<_>>())
}

/// A fact's value under its name.
const FACT: TextStyle = TextStyle {
    weight: MEDIUM,
    ..BODY
};

fn history(s: &InWindow, at: usize) -> El {
    let held = s.magic();
    let Some((id, history)) = held
        .detail()
        .and_then(|detail| Some((detail.memory.id, detail.history.get(at)?)))
    else {
        return el();
    };
    let name = writer_words(history.writer.as_ref());
    let kind = category_words(history.task.as_deref().unwrap_or(&history.reason));
    let what = format!("{kind} · {}", date(s, Some(history.at)));
    let undo = history.revision.and_then(|revision| {
        Commands::memory_undo(&held.view.destination.subject(), id, revision).ok()
    });
    let after = history
        .after
        .as_ref()
        .filter(|after| history.before.as_ref() != Some(after));
    col()
        .key(format!("mc-history-{at}"))
        .h(HISTORY_ROW)
        .min_w(0.)
        .gap(3.)
        .px(S8)
        .child(
            row()
                .min_w(0.)
                .items_center()
                .gap(5.)
                .child(label(name, 12., SEMIBOLD, s.palette.ink))
                .child(
                    label(what, 11., REGULAR, s.palette.ink_3)
                        .grow(1.)
                        .shrink()
                        .min_w(0.)
                        .truncate(),
                )
                .children(
                    history
                        .revision
                        .map(|_| detail_command(s, &undo_key(at), Action::Undo, undo)),
                ),
        )
        .children(after.map(|after| {
            words(after, 11., REGULAR, s.palette.ink_2)
                .wrap()
                .wrap_anywhere()
                .max_lines(1)
        }))
}

fn undo_key(at: usize) -> String {
    format!("mc-undo-{at}")
}

fn field(
    s: &InWindow,
    key: &'static str,
    caption: &'static str,
    edit: &TextEdit,
    single: bool,
) -> El {
    let p = &s.palette;
    let window = s.id();
    let shown = save_request(s).and_then(|params| {
        let control = ready_control(s, Slot::Detail, &params)?;
        Some((control, params))
    });
    let control = text_input(edit, BODY)
        .key(key)
        .label(caption)
        .color(p.ink)
        .caret(p.ink, p.text_selection)
        .min_w(0.)
        .w_full()
        .on_input_key(move |s, ev, tx| edit_key(s, key, shown.as_ref(), ev, tx));
    // Each field is edged and filled as the app's pickers are, so the
    // category's picker and the importance field beside it match.
    let boxed = |inner: El| {
        col()
            .w_full()
            .min_w(0.)
            .px(FIELD_INSET)
            .radius(RADIUS_CONTROL)
            .fill(p.sheet)
            .border(1., p.control_rule)
            .border_layout()
            .child(inner)
    };
    let control = if single {
        boxed(
            control
                .single_line()
                .placeholder("Not set", p.ink_3)
                .on_edit(move |s: &mut App| {
                    s.editor_or_spare(|s| {
                        let draft = s.windows.get_mut(window).magic.draft.as_mut()?;
                        Some(&mut draft.importance)
                    })
                }),
        )
        .h(CONTROL_REGULAR)
        .px(NUMBER_INSET)
        .justify_center()
    } else {
        // A memory can run to a long paragraph. The box grows with it up to
        // a limit and then scrolls inside, so its words never spill over
        // the rows below it.
        boxed(
            auto_grow(
                control.wrap_anywhere().on_edit(move |s: &mut App| {
                    s.editor_or_spare(|s| {
                        let draft = s.windows.get_mut(window).magic.draft.as_mut()?;
                        Some(&mut draft.says)
                    })
                }),
                SAYS_LINES.0,
                SAYS_LINES.1,
            )
            .min_h(SAYS_LEAST),
        )
        .py(S12)
    };
    // The importance field's name stands as far above it as the category's
    // name above its picker beside it.
    col()
        .gap(if single { S6 } else { S4 })
        .min_w(0.)
        .child(styled(caption, LABEL, p.ink_2))
        .child(control)
}

/// The row under the opened memory's fields: Save, with its key, and Undo
/// changes while anything of `draft` isn't saved, and otherwise the line that
/// says when a change reaches the Fonsos. It is one height with either, so
/// nothing under it moves as the person starts to type. Below it stands why
/// the last try was refused, and what to press where the memory's newer text
/// stands above, or which other memory's change Save waits for.
/// A save whose answer was lost keeps its Try again here, whatever the
/// fields hold by now.
fn save_row(s: &InWindow, draft: &Draft) -> El {
    let p = &s.palette;
    let line = row()
        .w_full()
        .min_w(0.)
        .h(CONTROL_SMALL)
        .gap(S8)
        .items_center();
    let params = save_request(s);
    let again = params
        .as_ref()
        .is_some_and(|params| goes_again(s, Slot::Detail, params));
    if !draft.unsaved() && !again {
        let note = styled(WORDS_NOTE, META, p.ink_3);
        return line.child(note.min_w(0.).shrink().truncate());
    }
    let waits = params
        .as_ref()
        .and_then(|params| waits_for(s, Slot::Detail, [params]));
    let words = rules::SAVE;
    let (save, refused) = bound_command(
        s,
        Slot::Detail,
        SAVE_EDIT,
        words,
        params,
        None,
        |ready, words| {
            let face = action::pointer_focus(p, words, Weight::Primary, Size::Compact, None, ready);
            face.key(SAVE_EDIT)
        },
    );
    let undo = action::compact(s, rules::UNDO_CHANGES, None, true, undo_edit);
    col()
        .w_full()
        .min_w(0.)
        .gap(S6)
        .child(
            line.child(save)
                .child(crate::ui::key_cap(Platform::current().words_commit(), p))
                .children(draft.unsaved().then(|| undo.key(UNDO_EDIT))),
        )
        .children(waits.map(|ids| waits_line(s, SHOW_SAVE, true, show_memory(ids))))
        .children(refused.map(|why| {
            let beside = why == MEMORY_CHANGED && draft.newer().is_some();
            let why = if beside {
                changed::PRESS_SAVE_AGAIN
            } else {
                why
            };
            rune::text(why.to_owned())
                .font(META)
                .color(p.ink_3)
                .wrap()
                .wrap_anywhere()
        }))
}

/// The text somebody else gave the opened memory while the person was
/// changing it, whole, under the field with their own words. Its button puts
/// it into the field, and while the keyboard is there the arrow and page
/// keys scroll it.
fn newer_text(s: &InWindow, newer: changed::Newer) -> El {
    let p = &s.palette;
    let words = rune::text(newer.text.to_owned())
        .font(BODY)
        .color(p.ink)
        .wrap()
        .wrap_anywhere()
        .selectable(!s.window().gate.looks_only());
    let shown = col()
        .key(NEWER)
        .role("group")
        .label(changed::NOW_SAYS)
        .w_full()
        .min_w(0.)
        .max_h(changed::LINES as f32 * NEWER_LINE)
        .scroll(ScrollSpec::default())
        // Where the last line in sight is an empty one, nothing else at rest
        // says that more words follow.
        .scroll_fade(ScrollFade::strength(2. * NEWER_LINE).linear().full_at(0.5))
        // The words stand under the field's, whose edge takes a point.
        .child(col().w_full().min_w(0.).px(FIELD_INSET + 1.).child(words))
        .scroll_bar(&s.kit);
    let button = action::button(p, changed::USE_THIS, Weight::Plain, Size::Compact, true)
        .key(USE_NEWER)
        .on_press(use_newer)
        .on_key(|s, ev, tx| {
            if ev.mods != Mods::default() || !tx.key_on_focused() {
                return false;
            }
            match ev.key {
                Key::Enter if tx.key_repeat() => {}
                Key::Enter => use_newer(s, tx),
                Key::Up => tx.scroll_by(NEWER, 0., -NEWER_LINE),
                Key::Down => tx.scroll_by(NEWER, 0., NEWER_LINE),
                Key::PageUp => tx.scroll_page(NEWER, -1),
                Key::PageDown => tx.scroll_page(NEWER, 1),
                _ => return false,
            }
            true
        });
    col()
        .w_full()
        .min_w(0.)
        .gap(S6)
        .child(styled(changed::NOW_SAYS, META, p.ink_3))
        .child(
            col()
                .w_full()
                .min_w(0.)
                .py(S8)
                .radius(RADIUS_CONTROL)
                .fill(p.sheet_2)
                .child(shown),
        )
        .children(newer.others.map(|others| {
            styled(others, META, p.ink_2)
                .wrap()
                .wrap_anywhere()
                .min_w(0.)
        }))
        .child(row().child(button))
}

/// Puts the newer text into the field. The button goes with it, so the
/// keyboard goes to the text, where one Undo brings the person's words back.
fn use_newer(s: &mut App, tx: &mut Tx) {
    let window = s.windows.id_of(tx.window_key());
    let Some(draft) = &mut s.windows.get_mut(window).magic.draft else {
        return;
    };
    if draft.newer().is_none() {
        return;
    }
    draft.use_newer();
    tx.instant();
    crate::ui::focus(tx, SAYS);
}

/// Keeps the opened memory's text and what it began from together, as Undo
/// and somebody else's changes leave them: see [`Draft::settle`].
pub(crate) fn settle_text(s: &mut App, tx: &Tx) {
    let Some(window) = s.windows.id(tx.window_key()) else {
        return;
    };
    let typing = tx.focused() == Some(SAYS);
    let draft = Shown::peek(&s.windows.get(window).magic).draft.as_ref();
    if draft.is_some_and(|draft| draft.unsettled(typing))
        && let Some(draft) = &mut s.windows.get_mut(window).magic.draft
    {
        draft.settle(typing);
    }
}

/// Opens the memory `ids` names, the one an open change was made to.
fn show_memory(ids: Vec<u64>) -> impl Fn(&mut App, &mut Tx) + Clone + 'static {
    move |s, tx| {
        let Some(&id) = ids.first() else { return };
        let held = &s.data.magic_context;
        s.windows.get_mut(tx.window_key()).magic.open(id, held);
        // The link goes with the memory it stood under.
        crate::ui::focus_when_shown(tx, CLOSE);
        s.wake_for_poll();
    }
}

/// Undo changes: puts every field back to what is saved. The button goes with
/// the changes, so the keyboard goes to the text.
fn undo_edit(s: &mut App, tx: &mut Tx) {
    if let Some(draft) = &mut s.windows.get_mut(tx.window_key()).magic.draft {
        draft.undo();
    }
    tx.instant();
    crate::ui::focus(tx, SAYS);
}

/// How high one line of the newer text stands, in the field's own type.
const NEWER_LINE: f32 = 18.;

/// The fewest and the most lines the memory's words take before they scroll.
const SAYS_LINES: (usize, usize) = (3, 12);

/// The request that saves the opened memory's changes, while there are any and
/// they can be saved.
fn edit_request(s: &InWindow) -> Option<AppPreviewRequest> {
    let held = s.magic();
    let id = held.detail()?.memory.id;
    let edit = held.view.draft.as_ref()?.edit()?;
    edit.preview(&held.view.destination.subject(), id).ok()
}

/// The same, or while there is nothing to save, an edit of nothing: it names
/// the command, so that an earlier save still open can be told of.
fn save_request(s: &InWindow) -> Option<AppPreviewRequest> {
    edit_request(s).or_else(|| {
        let held = s.magic();
        let id = held.detail()?.memory.id;
        let subject = held.view.destination.subject();
        rules::Edit::default().preview(&subject, id).ok()
    })
}

/// Keys in the opened memory's text and importance: Escape puts that field
/// back to what is saved, and ⌘Return (Ctrl+Return elsewhere) does what Save
/// does, as Return alone does in the importance.
fn edit_key(
    s: &mut App,
    key: &str,
    shown: Option<&(Control, AppPreviewRequest)>,
    ev: &KeyEvent,
    tx: &mut Tx,
) -> bool {
    let words = key == SAYS;
    if ev.key == Key::Escape && ev.mods == Mods::default() {
        if let Some(draft) = &mut s.windows.get_mut(tx.window_key()).magic.draft {
            if words {
                draft.undo_says();
            } else {
                draft.undo_importance();
            }
        }
        return true;
    }
    let saves = Platform::current().saves(mods(ev.mods));
    if ev.key != Key::Enter || !(saves || !words && ev.mods == Mods::default()) {
        return false;
    }
    if !tx.key_repeat()
        && let Some((control, params)) = shown
    {
        super::source::press(s, Slot::Detail, params, control, key, tx);
    }
    true
}

fn close(s: &mut App, tx: &mut Tx) {
    let window = s.windows.id_of(tx.window_key());
    let id = s.windows.get(window).magic.open_id();
    s.windows.get_mut(window).magic.close();
    if let Some(id) = id {
        crate::ui::focus_when_shown(tx, row_key(id));
    }
}

/// The opened memory, in the column beside the list: its words, kind and
/// importance to edit, its facts, its earlier revisions behind a disclosure
/// and what can be done with it, centred in the column up to a width.
pub(super) fn detail(s: &InWindow) -> El {
    let p = &s.palette;
    let held = s.magic();
    let mark = held
        .detail()
        .and_then(|detail| rules::Row::new(&detail.memory, rules::ListLayout::Place).mark);
    let title = row()
        .w_full()
        .min_w(0.)
        .h(CONTROL_REGULAR)
        .gap(S24)
        .items_center()
        .child(styled("Memory", HEADING, p.ink))
        .children(mark.map(|one| mark_chip(s, one)))
        .child(el().grow(1.))
        .child(pressable(
            row()
                .key(CLOSE)
                .role("button")
                .label("Close")
                .focusable(true)
                .cursor(Cursor::Pointer)
                .size(CONTROL_REGULAR, CONTROL_REGULAR)
                // Its cross stands at the end of the fields under it; the
                // button's room round the cross reaches into the margin.
                .mr((CLOSE_ICON - CONTROL_REGULAR) / 2.)
                .center()
                .radius(RADIUS_CONTROL)
                .hover_fill(p.sheet_2)
                .child(icon(&icons::X, CLOSE_ICON, p.ink_2).a11y_hidden()),
            close,
        ));
    let mut body = col()
        .w_full()
        .min_w(0.)
        .max_w(EDITOR_MOST)
        .pt(COLUMN_TOP)
        .pb(S24)
        .child(title);
    if let (Some(detail), Some(draft)) = (held.detail(), &held.view.draft) {
        let category = draft.category.as_deref().unwrap_or(&detail.memory.category);
        let category = category_words(category);
        let subject = held.view.destination.subject();
        let id = detail.memory.id;
        let count = detail.history.len();
        let history_open = held.view.history_open == Some(id);
        let shown_category = regular_field(selector(s, EDIT_CATEGORY, &category, DETAIL_FIELDS[1]));
        let rule = || el().w_full().h(1.).fill(p.rule);
        let note = |words: &str| {
            rune::text(words.to_owned())
                .font(META)
                .color(p.ink_3)
                .wrap()
                .wrap_anywhere()
        };
        body = body
            .child(
                field(s, SAYS, DETAIL_FIELDS[0], &draft.says, false)
                    .w_full()
                    .mt(S10),
            )
            .children(draft.newer().map(|newer| newer_text(s, newer).mt(S10)))
            .child(
                row()
                    .gap(S12)
                    .w_full()
                    .min_w(0.)
                    .mt(S16)
                    .child(
                        col()
                            .w(0.)
                            .grow(1.)
                            .min_w(0.)
                            .gap(S6)
                            .child(styled(DETAIL_FIELDS[1], LABEL, p.ink_2))
                            .child(shown_category),
                    )
                    .child(
                        field(s, IMPORTANCE, DETAIL_FIELDS[2], &draft.importance, true)
                            .w(IMPORTANCE_WIDTH)
                            .shrink(),
                    ),
            )
            .child(save_row(s, draft).mt(S10))
            .child(rule().mt(S16 + S6))
            .child(facts(s, &detail.memory).mt(FACTS_ABOVE))
            .child(rule().mt(S16 + S2))
            .child(
                // When the memory's words last changed, at the History row's
                // end; on a narrow column it takes a line of its own rather
                // than being cut.
                row()
                    .w_full()
                    .min_w(0.)
                    .mt(S12)
                    .gap(S8)
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .child(history_toggle(s, id, history_open))
                    .children(
                        detail
                            .memory
                            .text_changed_at
                            .map(|when| styled(last_changed(s, when), META, p.ink_3)),
                    ),
            )
            .children(history_open.then(|| history_list(s, count).mt(S8)))
            .children(open_undo(s).map(|words| note(words).mt(S6)))
            .children(
                undo_waits(s).map(|ids| waits_line(s, SHOW_UNDO, true, show_memory(ids)).mt(S6)),
            )
            .child(
                row().min_w(0.).gap(S10).mt(S12).children(
                    offered_actions(s, &detail.memory)
                        .into_iter()
                        .map(|action| {
                            let params = super::source::detail_request(&subject, id, action);
                            editor_command(s, &action_key("detail", action), action, params)
                        }),
                ),
            )
            .children(
                actions_wait(s, &detail.memory)
                    .map(|ids| waits_line(s, SHOW_ACTION, true, show_memory(ids)).mt(S6)),
            )
            .child(note(ACTIONS_NOTE).mt(S12));
    }
    col()
        .key(DETAIL)
        .grow(1.)
        .shrink()
        .h_full()
        .min_w(0.)
        .min_h(0.)
        .scroll(ScrollSpec::default())
        .child(
            row()
                .w_full()
                .min_w(0.)
                .justify_center()
                .px(EDITOR_MARGIN)
                .child(body),
        )
}

/// The words at the end of the History row: "Last changed" and the date
/// helper's words for `when`, read on in the sentence ("Last changed
/// yesterday", "Last changed 12 Dec").
fn last_changed(s: &App, when: i64) -> String {
    let date = date(s, Some(when));
    let mut rest = date.chars();
    let first: String = rest
        .next()
        .map(char::to_lowercase)
        .into_iter()
        .flatten()
        .collect();
    format!("Last changed {first}{}", rest.as_str())
}

/// The disclosure over the opened memory's earlier revisions. It is closed
/// each time a memory opens; while it is closed, no revision is listed or
/// offered to undo.
fn history_toggle(s: &InWindow, id: u64, open: bool) -> El {
    let p = &s.palette;
    let control = row()
        .key(HISTORY_TOGGLE)
        .role("button")
        .label(HISTORY)
        .expanded(open)
        .focusable(true)
        .cursor(Cursor::Pointer)
        .h(CONTROL_SMALL)
        .min_w(0.)
        .gap(S8)
        .items_center()
        .child(
            icon(
                if open {
                    &icons::CHEVRON_DOWN
                } else {
                    &icons::CHEVRON_RIGHT
                },
                14.,
                p.ink_3,
            )
            .a11y_hidden(),
        )
        .child(styled(HISTORY, TITLE, p.ink));
    pressable(control, move |s, tx| toggle_history(s, id, tx))
}

/// Opens or closes the history of memory `id`, if it is still the one this
/// window has open. Opening it puts its first rows in sight, which reads
/// their undo previews; closing it puts none in sight.
fn toggle_history(s: &mut App, id: u64, tx: &mut Tx) {
    let view = &mut s.windows.get_mut(tx.window_key()).magic;
    if view.open_id() != Some(id) {
        return;
    }
    if view.history_open == Some(id) {
        view.history_open = None;
        view.history_sight = 0..0;
    } else {
        view.history_open = Some(id);
        view.history_sight = 0..HISTORY_FIRST_SIGHT;
    }
    s.wake_for_poll();
}

/// How many rows of history a newly opened history counts as in sight
/// before the list reports what it shows.
const HISTORY_FIRST_SIGHT: usize = 6;
/// How high one row of a memory's history stands.
const HISTORY_ROW: f32 = 54.;

/// The opened memory's `count` earlier revisions, four rows high at most and
/// scrolling beyond that, building only the rows in sight.
fn history_list(s: &InWindow, count: usize) -> El {
    let window = s.id();
    col()
        .key("mc-history")
        .w_full()
        .h((count.min(4) as f32 * HISTORY_ROW).max(1.))
        .scroll(ScrollSpec::default())
        .child(
            col()
                .w_full()
                .growth(GrowthSpec::default())
                .virtual_rows(
                    count,
                    HISTORY_ROW,
                    move |_: &App, at| format!("slot-mc-history-{at}").into(),
                    move |s: &App, at| {
                        // Rune builds the rows in sight later, handing each the app.
                        let s = &InWindow::new(s, window);
                        col()
                            .w_full()
                            .min_w(0.)
                            .h(HISTORY_ROW)
                            .child(history(s, at))
                    },
                )
                .virtual_rows_version((
                    Shown::version(&s.data.magic_context),
                    Shown::version(&s.window().magic),
                    s.model.now,
                ))
                .virtual_overscan(0., 0.)
                .on_visible_rows(move |s: &mut App, range| {
                    if let Some(state) = s.windows.live_mut(window)
                        && state.magic.history_sight != range
                    {
                        Shown::quiet(&mut state.magic).history_sight = range;
                        s.wake_for_poll();
                    }
                    false
                }),
        )
}

/// What can be done with the opened memory: what fits its status, and an
/// earlier press on it whose answer was lost, whatever the memory is by now.
fn offered_actions(s: &InWindow, memory: &Memory) -> Vec<Action> {
    let subject = s.magic().view.destination.subject();
    let fit = rules::detail_actions(memory);
    [Action::Archive, Action::Restore, Action::Delete]
        .into_iter()
        .filter(|&action| {
            fit.contains(&action)
                || super::source::detail_request(&subject, memory.id, action)
                    .is_some_and(|params| goes_again(s, Slot::Detail, &params))
        })
        .collect()
}

/// The other memory whose change one of those buttons waits for.
fn actions_wait(s: &InWindow, memory: &Memory) -> Option<Vec<u64>> {
    let subject = s.magic().view.destination.subject();
    let buttons: Vec<_> = offered_actions(s, memory)
        .into_iter()
        .filter_map(|action| super::source::detail_request(&subject, memory.id, action))
        .collect();
    waits_for(s, Slot::Detail, &buttons)
}

/// An Undo of the opened history, while one is shown.
fn any_undo(s: &InWindow) -> Option<AppPreviewRequest> {
    let held = s.magic();
    let detail = held.detail()?;
    let id = detail.memory.id;
    if held.view.history_open != Some(id) {
        return None;
    }
    let revision = detail.history.iter().find_map(|row| row.revision)?;
    Commands::memory_undo(&held.view.destination.subject(), id, revision).ok()
}

/// What became of an Undo of this memory whose answer was lost.
fn open_undo(s: &InWindow) -> Option<&'static str> {
    let dispatch = s.magic().view.commands.get(&Slot::Detail)?;
    let open = dispatch.unsettled(&any_undo(s)?.id)?;
    open.again.is_some().then_some(open.words)
}

/// The other memory whose Undo those of the opened history wait for.
fn undo_waits(s: &InWindow) -> Option<Vec<u64>> {
    waits_for(s, Slot::Detail, [&any_undo(s)?])
}

/// Keep the same one-press or hold check as the list commands. Only the
/// button's appearance changes in the full editor.
fn editor_command(
    s: &InWindow,
    key: &str,
    action: Action,
    params: Option<AppPreviewRequest>,
) -> El {
    let words = action.words();
    let (weight, glyph) = match action {
        Action::Archive => (Weight::Plain, Some(&icons::ARCHIVE)),
        Action::Delete => (Weight::PlainDanger, None),
        _ => (Weight::Plain, None),
    };
    bind_command(s, Slot::Detail, key, words, params, None, |ready, words| {
        action::pointer_focus(&s.palette, words, weight, Size::Form, glyph, ready)
            .key(key.to_owned())
            .min_w(0.)
            .shrink()
    })
}

/// The opened memory's controls above its actions, in the order Tab takes
/// them. Save is among them only while it can be pressed.
fn detail_controls(s: &InWindow, draft: Option<&Draft>) -> impl Iterator<Item = &'static str> {
    let params = save_request(s);
    let save = params
        .as_ref()
        .filter(|params| ready(s, Slot::Detail, params));
    let unsaved = draft.is_some_and(Draft::unsaved);
    let waits = params
        .as_ref()
        .filter(|_| unsaved)
        .and_then(|params| waits_for(s, Slot::Detail, [params]));
    let newer = draft.and_then(|draft| draft.newer());
    [SAYS]
        .into_iter()
        .chain(newer.map(|_| USE_NEWER))
        .chain([EDIT_CATEGORY, IMPORTANCE])
        .chain(save.map(|_| SAVE_EDIT))
        .chain(unsaved.then_some(UNDO_EDIT))
        .chain(waits.map(|_| SHOW_SAVE))
        .chain([HISTORY_TOGGLE])
}

pub(super) fn controls(s: &InWindow, controls: &mut Vec<(String, Option<&'static str>)>) {
    let held = s.magic();
    if held.view.destination != Destination::You {
        controls.push((SEARCH.into(), None));
        controls.push((CATEGORY.into(), None));
        controls.push((STATUS.into(), None));
    }
    let subject = held.view.destination.subject();
    if let Some(bar) = held.bulk_bar() {
        for action in bulk_actions(s, bar.actions, bar.ids) {
            if action == Action::Clear {
                controls.push((CLEAR.into(), None));
            } else if let Some(params) = bulk_request(&subject, action, bar.ids)
                && ready(s, Slot::Bulk, &params)
            {
                controls.push((action_key("bulk", action), None));
            }
        }
        controls.extend(bulk_waits(s).map(|_| (SHOW_PICKS.into(), None)));
    }
    let lines = held.lines();
    let first = lines
        .iter()
        .find(|line| matches!(line, Line::Memory(..)))
        .map(line_key);
    let current = held
        .view
        .row_focus
        .filter(|id| {
            lines
                .iter()
                .any(|line| matches!(line, Line::Memory(_, _, row) if id == row))
        })
        .map(row_key);
    for line in &lines {
        let key = line_key(line);
        if matches!(line, Line::Category(..)) || current.as_ref().or(first.as_ref()) == Some(&key) {
            controls.push((key, Some(LIST)));
        }
    }
    if held
        .workspace_line(s.data.projects.registry.as_ref())
        .is_some()
    {
        controls.push((WORKSPACE.into(), Some(LIST)));
    }
    if held.view.open_id().is_some() {
        controls.push((CLOSE.into(), Some(DETAIL)));
    }
    if let Some(detail) = held.detail() {
        let id = detail.memory.id;
        controls.extend(
            detail_controls(s, held.view.draft.as_ref()).map(|key| (key.into(), Some(DETAIL))),
        );
        // A closed history lists no revision, so none of its undos takes a
        // stop.
        let shown = if held.view.history_open == Some(id) {
            held.view.history_sight.clone()
        } else {
            0..0
        };
        for at in shown {
            if let Some(revision) = detail.history.get(at).and_then(|row| row.revision)
                && let Ok(params) = Commands::memory_undo(&subject, id, revision)
                && ready(s, Slot::Detail, &params)
            {
                controls.push((undo_key(at), Some("mc-history")));
            }
        }
        controls.extend(undo_waits(s).map(|_| (SHOW_UNDO.into(), Some(DETAIL))));
        for action in offered_actions(s, &detail.memory) {
            if let Some(params) = super::source::detail_request(&subject, id, action)
                && ready(s, Slot::Detail, &params)
            {
                controls.push((action_key("detail", action), Some(DETAIL)));
            }
        }
        controls
            .extend(actions_wait(s, &detail.memory).map(|_| (SHOW_ACTION.into(), Some(DETAIL))));
    }
}

pub(super) fn ready(s: &InWindow, slot: Slot, params: &AppPreviewRequest) -> bool {
    ready_control(s, slot, params).is_some()
}
