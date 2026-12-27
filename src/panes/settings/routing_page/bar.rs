//! The bar along the bottom of the four tabs while their draft holds a
//! change: what routing says saving would change, Discard and Save changes.
//! It also says what keeps the page from taking changes, and how the last
//! save ended. It is the same in every window.
//!
//! [`Bar::of`] reads what stands on it. Save changes is a write, so its press
//! goes by the input gate ([`crate::gate`]), which lets one press of the
//! person's do exactly one thing: here saving the very draft the button was
//! drawn for ([`save`]).

use std::hash::{DefaultHasher, Hash, Hasher};

use alfonso_core::gate::Operation;
use alfonso_core::panes::settings::routing_page::check::Unsavable;
use alfonso_core::panes::settings::routing_page::draft::{Off, RequestId, Unused};
use alfonso_core::panes::settings::routing_page::save::{NotSaved, NotYet, Says};
use alfonso_core::panes::settings::routing_page::words::{self, Effect, Named, Taker};
use alfonso_core::panes::settings::{ABSENT, safety};
use rune::{Color, El, LiveRegion, ScrollFade, ScrollSpec, Tx, col, row, text};

use super::{
    CARD_GAP, DOT_GAP, SMALL, STRONG, dot, link, part_key, saved_words, shows_own_draft, tint,
    try_again, unpressable, wrapping,
};
use crate::palette::Palette;
use crate::panes::settings::{Fit, fields, views, views_mut};
use crate::source::routing_page::presses;
use crate::state::{App, InWindow};
use crate::ui::action::{Size, Weight};
use crate::ui::scale::{BODY, RADIUS_DIALOG, S2, S4, S8, S12, S16};

/// The bar's widest, its room inside and under it, the least width its
/// words keep before the buttons go under them, and its shadow.
const WIDEST: f32 = 900.;
const PAD_X: f32 = 18.;
const PAD_Y: f32 = 14.;
const BELOW: f32 = 18.;
const WORDS_LEAST: f32 = 250.;
const SHADOW_Y: f32 = 12.;
const SHADOW_BLUR: f32 = 40.;
const SHADOW: f32 = 0.2;
/// How much of the pane's height the list of changes takes before it
/// scrolls, so that the tab above it stays in sight.
const LIST_SHARE: f32 = 0.35;
/// The height that everything in the pane but the list needs: the title, the
/// row of tabs, the bar's own words and buttons, and a strip of the tab. In a
/// low pane the list takes only what this leaves.
const BESIDE_LIST: f32 = 310.;
/// The list's least height, about two lines, however low the pane is.
const LIST_LEAST: f32 = 44.;
/// A pane lower than this keeps less room round the bar and inside it.
const LOW: f32 = 420.;
/// How far one press of an arrow key scrolls that list.
const LIST_STEP: f32 = 40.;
/// How much of its edge fades where more of it waits.
const LIST_FADE: f32 = 16.;
/// The least height of a line in it.
const LIST_LINE: f32 = 20.;
/// The width of the words before a line: Before, After.
const WHEN_WIDTH: f32 = 48.;

/// Discard and Save changes, by their parts of the page's keys.
pub(super) const DISCARD: &str = "discard";
pub(super) const SAVE: &str = "save";
pub(super) const SHOW_ALL: &str = "show-all";
/// The bar's first words, and its list of changes.
pub(super) const HEAD: &str = "bar-head";
const LIST: &str = "bar-list";

/// A button of the bar.
#[derive(Clone, Debug, PartialEq)]
enum Button<T> {
    Gone,
    /// It keeps its place, and can't be pressed now.
    Off,
    On(T),
}

/// What stands on the bar.
struct Bar {
    /// The first words, which stand out.
    head: String,
    /// Whether they say that the settings were saved, which is announced on
    /// its own, also where the page has gone by then.
    saved: bool,
    /// What else there is to know, a line each.
    lines: Vec<String>,
    /// The failed request that Try again sends once more.
    again: Option<RequestId>,
    /// What saving the draft would change, while there is one.
    effect: Option<Effect>,
    discard: Button<()>,
    save: Button<Operation>,
}

impl Bar {
    /// None while there is nothing to save and nothing to say.
    fn of(s: &App) -> Option<Self> {
        let inbox = &s.data.routing_page;
        let (draft, save) = (inbox.draft(), inbox.save());
        let (says, off) = (save.says(draft), draft.off());
        let holds = draft.holds_change();
        let operation = presses::save_operation(&s.data);
        let mut lines = Vec::new();
        let mut again = None;
        // Whether the draft can be saved from here, once nothing is on its
        // way. In every other state only Discard goes on from it.
        let mut open = false;
        let head = match (says, off) {
            (Some(Says::Saving), _) => Some(words::SAVING.to_owned()),
            (Some(Says::WaitingForCheck), _) => Some(safety::waiting().to_owned()),
            (Some(Says::Uncertain), _) => Some(words::CANT_TELL.to_owned()),
            (_, Some(Off::NotEligible)) if holds => Some(words::CANT_TAKE_CHANGES.to_owned()),
            (_, Some(Off::Stale)) => Some(words::STALE.to_owned()),
            (_, Some(Off::Failed(failed))) => {
                again = Some(failed);
                Some(words::CHANGE_FAILED.to_owned())
            }
            (Some(Says::Saved(when)), _) => Some(saved_words(s, *when)),
            (Some(Says::NotSaved(why)), _) => {
                open = true;
                let (head, more) = not_saved(why);
                lines.extend(more);
                Some(head)
            }
            (None, _) if holds => {
                open = true;
                Some(words::NOT_SAVED_YET.to_owned())
            }
            (None, _) => None,
        };
        // Once the page was read, a new read of it is said here, beside the
        // last page, which stays on the screen with its controls off.
        if draft.page().is_some() {
            match off {
                Some(Off::ReadFailed(failed)) => {
                    again = Some(failed);
                    lines.push(words::READ_FAILED.to_owned());
                }
                Some(Off::Reading) if head.is_none() => lines.push(words::READING.to_owned()),
                _ => {}
            }
        }
        lines.extend(draft.unused().map(|unused| {
            match unused {
                Unused::SettingsChanged => words::PRESS_DROPPED,
                Unused::LinkChanged => words::PRESS_LOST_LINK,
            }
            .to_owned()
        }));
        if let Err(NotYet::Unsavable(why)) = &operation {
            lines.push(
                match why {
                    Unsavable::NotHere => words::SAVE_IN_ADVANCED,
                    Unsavable::Unread => words::CANT_CHECK_YET,
                }
                .to_owned(),
            );
        }
        let head = match head {
            Some(head) => head,
            None if lines.is_empty() => return None,
            None => lines.remove(0),
        };
        let saved = matches!(says, Some(Says::Saved(_)));
        let runs = save.runs() && !save.can_discard(draft);
        // After a discard or a save the last page still lists what its
        // draft changed, and nothing of that waits to be saved any more.
        let current = draft.page().filter(|_| holds && draft.draft().is_some());
        let effect =
            current.and_then(|page| Effect::of(page, &crate::source::routing_page::names(s, page)));
        let discard = match (holds, save.can_discard(draft)) {
            (false, _) => Button::Gone,
            (true, false) => Button::Off,
            (true, true) => Button::On(()),
        };
        // CortexKit's service restarted and doesn't know this copy any more:
        // nothing can be saved, and Alfonso waits for these changes to go
        // before it opens again. The bar says only that then, in place of how
        // the draft and its save stand.
        if holds && crate::module_health::recovery::restarted::stands(s) {
            return Some(Self {
                head: alfonso_core::service_restart::DISCARD_FIRST.to_owned(),
                saved: false,
                lines: Vec::new(),
                again: None,
                effect,
                discard,
                save: Button::Off,
            });
        }
        Some(Self {
            head,
            saved,
            lines,
            again,
            effect,
            discard,
            save: match operation {
                _ if !(open || runs) => Button::Gone,
                Ok(operation) => Button::On(operation),
                Err(_) => Button::Off,
            },
        })
    }
}

/// Why nothing was saved: the first words, and a line for each further
/// reason.
fn not_saved(why: &NotSaved) -> (String, Vec<String>) {
    let only = |words: &str| (words.to_owned(), Vec::new());
    match why {
        NotSaved::Declined => only(words::CHECK_DECLINED),
        NotSaved::OtherEffect => only(words::EFFECT_CHANGED),
        NotSaved::Unchecked => only(words::CHANGE_UNCHECKED),
        NotSaved::Mismatch => only(words::PLAN_DIFFERS),
        NotSaved::NoAnswer => only(words::NO_ANSWER),
        NotSaved::LinkChanged => only(words::LINK_CHANGED),
        NotSaved::Refused(reasons) => match reasons.split_first() {
            Some((first, more)) => (words::not_saved(first), more.to_vec()),
            None => only(words::PLAN_DIFFERS),
        },
    }
}

/// The bar of the window `s`, on one of the four tabs.
pub(in crate::panes::settings) fn bar(s: &InWindow, pane: u64, fit: Fit) -> Option<El> {
    if !shows_own_draft(s, s.id()) {
        return None;
    }
    let bar = Bar::of(s)?;
    let p = &s.palette;
    let height = crate::panes::room(pane).map(|[_, height]| height);
    let low = height.is_some_and(|height| height < LOW);
    let lists = bar.effect.is_some() && bar.save != Button::Gone;
    let head = wrapping(&bar.head, STRONG, p.ink)
        .shrink()
        .key(part_key(pane, HEAD))
        .role("status")
        .label(&bar.head)
        .live_region(if bar.saved {
            LiveRegion::Off
        } else {
            LiveRegion::Polite
        });
    let said = col()
        .w(0.)
        .grow(1.)
        .shrink()
        .min_w(WORDS_LEAST)
        .gap(S2)
        .child(
            row()
                .min_w(0.)
                .gap(S8)
                .center_y()
                .flex_wrap()
                .child(head)
                .children(lists.then(|| wrapping(words::WHAT_CHANGES, SMALL, p.ink_3))),
        )
        .children(
            bar.lines
                .iter()
                .map(|line| wrapping(line, BODY, p.ink).role("status").label(line)),
        )
        .children(
            bar.effect
                .as_ref()
                .map(|effect| changes(s, pane, height, effect)),
        );
    let face = row()
        .key(part_key(pane, "bar"))
        .w_full()
        .max_w(WIDEST)
        .min_w(0.)
        .gaps(if low { S8 } else { S16 }, S16)
        .center_y()
        .flex_wrap()
        .px(PAD_X)
        .py(if low { S8 } else { PAD_Y })
        .radius(RADIUS_DIALOG)
        .fill(p.raised)
        .border(1., p.control_rule)
        .border_layout()
        .shadow(SHADOW_Y, SHADOW_BLUR, p.shadow.alpha(SHADOW))
        .child(said)
        .children(bar.again.map(|failed| try_again(p, pane, failed)))
        .children(discard(p, pane, &bar.discard))
        .children(save(p, pane, bar.save));
    Some(
        row()
            .w_full()
            .min_w(0.)
            .justify_center()
            .px(fit.side)
            .pt(if low { S4 } else { CARD_GAP })
            .pb(if low { S8 } else { BELOW })
            .child(face),
    )
}

fn discard(p: &Palette, pane: u64, state: &Button<()>) -> Option<El> {
    if *state == Button::Gone {
        return None;
    }
    let on = matches!(state, Button::On(()));
    let face = fields::command(p, words::DISCARD, Weight::Plain, Size::Form, on);
    let key = part_key(pane, DISCARD);
    if !on {
        return Some(unpressable(face, false).key(key));
    }
    Some(fields::activate(face, key, move |s: &mut App, tx| {
        presses::discard(s, tx.window_key());
        crate::ui::focus(tx, crate::holder::pane_key(pane));
    }))
}

/// What Save changes was drawn for: the operation of its press in short, 0
/// while it is off, or None without the button.
fn drawn_for(state: &Button<Operation>) -> Option<u64> {
    match state {
        Button::Gone => None,
        Button::Off => Some(0),
        Button::On(operation) => {
            let mut hasher = DefaultHasher::new();
            operation.target.hash(&mut hasher);
            Some(hasher.finish())
        }
    }
}

/// Save changes. Its parent is keyed by the edits it was drawn for, so a
/// pointer held on it while they change comes up on nothing, and a press
/// counts only while they are still the ones drawn.
fn save(p: &Palette, pane: u64, state: Button<Operation>) -> Option<El> {
    let face = |on| fields::command(p, words::SAVE, Weight::Primary, Size::Form, on);
    let key = part_key(pane, SAVE);
    let drawn = drawn_for(&state)?;
    let button = match state {
        Button::Gone => return None,
        Button::Off => unpressable(face(false), false).key(key.clone()),
        Button::On(operation) => {
            let control = key.clone();
            let press = move |s: &mut App, tx: &mut Tx| {
                if presses::save_operation(&s.data).as_ref() == Ok(&operation) {
                    presses::press_save(s, &control, tx);
                }
            };
            fields::activate(face(true), key.clone(), press)
        }
    };
    let button = button.on_focus_change(move |s: &mut App, focused, tx: &mut Tx| {
        if focused {
            return;
        }
        // Another button in this one's place takes the keyboard over. Else
        // it would go to Discard beside it, and the next Return with it.
        match Bar::of(s).and_then(|bar| drawn_for(&bar.save)) {
            Some(now) if now == drawn => {}
            Some(_) => crate::ui::focus_when_shown(tx, key.clone()),
            None => crate::ui::focus(tx, crate::holder::pane_key(pane)),
        }
    });
    Some(
        row()
            .key(part_key(pane, &format!("save-{drawn:x}")))
            .child(button),
    )
}

/// What saving would change, in a list that scrolls when it is long. The
/// link that unfolds it stands under it, always in sight. `height` is the
/// pane's, once it was laid out.
fn changes(s: &InWindow, pane: u64, height: Option<f32>, effect: &Effect) -> El {
    let p = &s.palette;
    let window = s.id();
    let all = views(s, window).routing_page.all_changes;
    let plain = |line: &String| wrapping(line, BODY, p.ink);
    let list = col()
        .w_full()
        .min_w(0.)
        .gap(S4)
        .children(effect.listed(all).iter().map(|task| {
            let side = |takers: &Option<Vec<Taker>>| match takers {
                Some(takers) => takers
                    .iter()
                    .map(|taker| (tint_of(s, taker.model.as_deref()), taker.said.clone()))
                    .collect(),
                None => vec![(None, ABSENT.to_owned())],
            };
            change(&task.name, [side(&task.before), side(&task.after)], p)
        }))
        .children(effect.panels.iter().map(|panel| {
            let side = |seats: &[Named]| {
                if seats.is_empty() {
                    return vec![(None, words::NOBODY.to_owned())];
                }
                seats
                    .iter()
                    .map(|seat| (tint_of(s, Some(&seat.model)), seat.name.clone()))
                    .collect()
            };
            change(&panel.name, [side(&panel.before), side(&panel.after)], p)
        }))
        .children(effect.settings.iter().map(plain))
        .children(effect.rules.iter().map(plain))
        .children(effect.chat.iter().map(plain))
        .children(effect.uncounted.iter().map(plain))
        .children(effect.nothing.map(|said| wrapping(said, BODY, p.ink)))
        .children(effect.unknown.iter().map(|why| wrapping(*why, BODY, p.ink)))
        .children(
            effect
                .warnings
                .iter()
                .map(|warning| wrapping(warning, BODY, p.page_warning)),
        );
    let key = part_key(pane, LIST);
    let most = height.map(|height| {
        let share = height * LIST_SHARE;
        share.min(height - BESIDE_LIST).max(LIST_LEAST)
    });
    let view = col()
        .key(key.clone())
        .w_full()
        .min_w(0.)
        .mt(S2)
        .role("group")
        .label(words::WHAT_CHANGES)
        .scroll(ScrollSpec::default())
        .scroll_fade(ScrollFade::strength(LIST_FADE).linear().full_at(0.5));
    let view = match most {
        Some(most) => view.max_h(most),
        None => view,
    };
    // Only a list that may be cut needs the keyboard to scroll it. Its
    // lines can wrap, so one that seems to fit in half the room does.
    let blocks = effect.listed(all).len() + effect.panels.len();
    let lines = 3 * blocks + effect.settings.len() + effect.uncounted.len() + effect.warnings.len();
    let long = most.is_some_and(|most| lines as f32 * LIST_LINE > most / 2.);
    let view = if long {
        crate::ui::scrolled_by_keys(view, key, LIST_STEP)
    } else {
        view
    };
    col()
        .w_full()
        .min_w(0.)
        .gap(S4)
        .child(view.child(list))
        .children((effect.folds() && !all).then(|| {
            row().child(link(
                pane,
                SHOW_ALL,
                words::SHOW_ALL_CHANGES,
                p,
                move |s, _| {
                    if s.windows.has(window) {
                        views_mut(s, window).routing_page.all_changes = true;
                    }
                },
            ))
        }))
}

/// The colour of `model`, or none for the jobs no model takes.
fn tint_of(s: &App, model: Option<&str>) -> Option<Color> {
    model.map(|model| tint(s, model))
}

/// One task or group of reviewers, before and after.
fn change(name: &str, sides: [Vec<(Option<Color>, String)>; 2], p: &Palette) -> El {
    let [before, after] = sides;
    col()
        .w_full()
        .min_w(0.)
        .gap(S2)
        .child(wrapping(name, STRONG, p.ink))
        .child(side(words::BEFORE, before, p))
        .child(side(words::AFTER, after, p))
}

/// One side of a change after the words `when`. The items wrap beside
/// those words, not under them.
fn side(when: &str, items: Vec<(Option<Color>, String)>, p: &Palette) -> El {
    let items = items.into_iter().map(|(colour, said)| {
        row().min_w(0.).center_y().children(colour.map(dot)).child(
            wrapping(said, BODY, p.ink)
                .shrink()
                .ml(if colour.is_some() { DOT_GAP } else { 0. }),
        )
    });
    row()
        .w_full()
        .min_w(0.)
        .items_start()
        .child(
            text(when.to_owned())
                .font(BODY)
                .color(p.ink_3)
                .w(WHEN_WIDTH),
        )
        .child(
            row()
                .w(0.)
                .grow(1.)
                .shrink()
                .min_w(0.)
                .gaps(S2, S12)
                .center_y()
                .flex_wrap()
                .children(items),
        )
}
