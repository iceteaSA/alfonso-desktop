//! What the person chooses on the Simulation tab: the task, how hard the job
//! is on each of the two scales, by a slider or by an example, and the plans
//! to pretend are out of quota.

use alfonso_core::panes::settings::routing_page::simulation::{self as rules, DIFFICULTY};
use alfonso_core::panes::settings::routing_page::words::{self, Names};
use alfonso_core::wire::routing_page::{Applies, Number, Page};
use rune::{Cursor, El, TextStyle, Tx, col, el, row, text};
use rune_kit::headless::Slider;

use super::super::super::fields;
use super::super::{LEADING, SMALL, STRONG, part_key, unpressable, wrapping};
use super::{View, change, end_drag, is_on, undo_drag};
use crate::icons;
use crate::menu::{Item, Opened, trigger};
use crate::palette::Palette;
use crate::state::{App, InWindow, WindowId};
use crate::ui::scale::{CONTROL_REGULAR, S4, S6, S8, S12, pill};
use crate::ui::{SEMIBOLD, icon};

/// A slider: its height, its track's height, and the knob with its ring.
const SLIDER: f32 = 26.;
const TRACK: f32 = 6.;
const KNOB: f32 = 20.;
const KNOB_RING: f32 = 2.;
const KNOB_SHADOW: f32 = 0.2;
/// The number a slider stands at.
const VALUE_SIZE: f32 = 19.;
const VALUE: TextStyle = TextStyle::new(VALUE_SIZE, SEMIBOLD).lh(VALUE_SIZE * LEADING);
/// The room under a slider, and under the examples.
const SLIDER_BELOW: f32 = 14.;
const EXAMPLES_BELOW: f32 = 16.;
/// How strong the ground and the edge are of a plan that counts as out of
/// quota, and how strong a control is that takes nothing now.
const OUT_GROUND: f32 = 0.1;
const OUT_EDGE: f32 = 0.4;
const OFF: f32 = 0.5;
/// The room round a small round button's words, and its mark.
const CHIP_PAD_X: f32 = 11.;
const CHIP_PAD_Y: f32 = S4;
const CHIP_MARK: f32 = 12.;
/// The widest the task's name stands on its button.
const TASK_WIDEST: f32 = 260.;

/// The parts of the page's keys these controls have.
pub(super) const TASK: &str = "simulation-task";

pub(super) fn example_part(at: usize) -> String {
    format!("simulation-example-{at}")
}

pub(super) fn plan_part(plan: &str) -> String {
    format!("simulation-out-{plan}")
}

/// One of the two scales of a job.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Scale {
    Iq,
    Eq,
}

impl Scale {
    /// Its name, and what it stands for.
    fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::Iq => words::IQ,
            Self::Eq => words::EQ,
        }
    }

    pub(super) fn part(self) -> &'static str {
        match self {
            Self::Iq => "simulation-iq",
            Self::Eq => "simulation-eq",
        }
    }

    fn value(self, view: &mut View) -> &mut Number {
        match self {
            Self::Iq => &mut view.iq,
            Self::Eq => &mut view.eq,
        }
    }
}

/* ----------------------------------------------------------------- the task */

/// The task the job is for, and the list to pick another from.
pub(super) fn task_picker(s: &InWindow, pane: u64, names: &Names, task: &str) -> El {
    let p = &s.palette;
    let window = s.id();
    let key = part_key(pane, TASK);
    let open = s
        .windows
        .get(window)
        .menu
        .as_ref()
        .is_some_and(|menu| menu.anchored_to(&key));
    let name = names.task(task);
    let face = fields::dropdown(&name, p)
        .label(format!("{}: {name}", words::TASK))
        .max_w(TASK_WIDEST);
    let button = if is_on(s, window) {
        let anchor = key.clone();
        fields::activate(trigger(face, open), key, move |s: &mut App, tx| {
            if let Some(menu) = task_menu(s, window, anchor.clone()) {
                menu.show(s, tx);
            }
        })
    } else {
        off(face.key(key))
    };
    row()
        .min_w(0.)
        .shrink()
        .gap(S8)
        .center_y()
        .child(
            text(words::TASK)
                .font(SMALL)
                .color(p.ink_3)
                .nowrap()
                .a11y_hidden(),
        )
        .child(button)
}

fn task_menu(s: &App, window: WindowId, anchor: String) -> Option<Opened> {
    let page = s.data.routing_page.draft().page()?;
    let view = &super::views(s, window).routing_page.simulation;
    let listed = rules::listed(page, &Names::of(page));
    let picked = view.task(page);
    let at = listed
        .iter()
        .position(|each| Some(each.task.as_str()) == picked);
    let items = listed
        .into_iter()
        .map(|each| {
            Item::action(each.name, move |s: &mut App, _| {
                change(s, window, |view| view.task = Some(each.task));
            })
        })
        .collect();
    Some(
        Opened::new(anchor, words::TASK, items)
            .checked(at)
            .highlight_checked(),
    )
}

/// `face` of a control that takes nothing now.
fn off(face: El) -> El {
    unpressable(face, false).opacity(OFF)
}

/* ----------------------------------------------------------- the difficulty */

/// The sliders of the scales that count for the task, and the examples that
/// set both.
pub(super) fn difficulty(s: &InWindow, pane: u64, view: &View, applies: Applies) -> Vec<El> {
    let on = is_on(s, s.id());
    let scales = [
        (Scale::Iq, view.iq, applies.iq),
        (Scale::Eq, view.eq, applies.eq),
    ];
    let mut drawn: Vec<El> = scales
        .into_iter()
        .filter(|(.., counts)| *counts)
        .map(|(scale, at, _)| slider(s, pane, scale, at, on))
        .collect();
    if !drawn.is_empty() {
        drawn.push(examples(s, pane, on));
    }
    drawn
}

/// One scale: its name with what it stands for, the number, and the slider.
fn slider(s: &InWindow, pane: u64, scale: Scale, at: Number, on: bool) -> El {
    let p = &s.palette;
    let window = s.id();
    let (name, about) = scale.words();
    let words = row()
        .w_full()
        .min_w(0.)
        .gap(S12)
        .items_baseline()
        .a11y_hidden()
        .child(
            row()
                .w(0.)
                .grow(1.)
                .min_w(0.)
                .gap(S4)
                .items_baseline()
                .child(text(name).font(STRONG).color(p.ink).nowrap())
                .child(wrapping(about, SMALL, p.ink_3).shrink()),
        )
        .child(text(at.to_string()).font(VALUE).color(p.ink).nowrap());
    let mut control = Slider::new(part_key(pane, scale.part()), at.get() as f32)
        .range(*DIFFICULTY.start() as f32..=*DIFFICULTY.end() as f32)
        .step(1.)
        .knob_size(KNOB)
        .label(format!("{name}, {about}"))
        .value_text(at.to_string());
    if on {
        control = control
            .on_change_tx(move |s: &mut App, value, done, _: &mut Tx| {
                slid(s, window, scale, value, done);
            })
            .on_cancel_tx(move |s: &mut App, _: &mut Tx| undo_drag(s, window));
    }
    let along = control.spec().frac(at.get() as f32);
    let control = control.content(track(along, on, p)).build();
    let control = if on {
        control
    } else {
        unpressable(control, false)
    };
    col()
        .w_full()
        .min_w(0.)
        .mb(SLIDER_BELOW)
        .child(words)
        .child(control)
}

/// A slider moved to `value`, for good or, while the pointer still holds its
/// knob, for now. Routing is asked about both.
fn slid(s: &mut App, window: WindowId, scale: Scale, value: f32, done: bool) {
    let to = Number::from(value.round().max(0.) as u32);
    change(s, window, |view| {
        if !done {
            view.dragged_from.get_or_insert((view.iq, view.eq));
        }
        *scale.value(view) = to;
    });
    if done {
        end_drag(s, window);
    }
}

/// A slider's track, with its knob `along` the way, from 0 to 1.
fn track(along: f32, on: bool, p: &Palette) -> El {
    let line = el()
        .pin(Some(0.), Some((SLIDER - TRACK) / 2.), Some(0.), None)
        .h(TRACK)
        .radius(pill(TRACK))
        .fill(p.rule_2)
        .a11y_hidden();
    let knob = el()
        .size(KNOB, KNOB)
        .shrink_by(0.)
        .radius(pill(KNOB))
        .fill(p.raised)
        .border(KNOB_RING, if on { p.ink } else { p.ink_4 })
        .border_layout()
        .shadow(1., 3., p.shadow.alpha(KNOB_SHADOW))
        .a11y_hidden();
    row()
        .w_full()
        .min_w(KNOB)
        .h(SLIDER)
        .center_y()
        .radius(pill(SLIDER))
        .cursor(if on { Cursor::Pointer } else { Cursor::Default })
        .child(line)
        // Twice the share, so that the two always add up to all the room
        // there is, whatever is lost in rounding.
        .child(el().w(0.).grow(2. * along))
        .child(knob)
        .child(el().w(0.).grow(2. * (1. - along)))
}

/// Kinds of job, each of which sets both scales.
fn examples(s: &InWindow, pane: u64, on: bool) -> El {
    let p = &s.palette;
    let window = s.id();
    let chips = rules::EXAMPLES
        .into_iter()
        .enumerate()
        .map(|(at, example)| {
            let face = chip(example.name, None, false, p).role("button");
            let key = part_key(pane, &example_part(at));
            if !on {
                return off(face.key(key));
            }
            pressed(face, key, move |s: &mut App| {
                change(s, window, |view| {
                    (view.iq, view.eq) = (example.iq.into(), example.eq.into());
                });
            })
        });
    chips_row().mb(EXAMPLES_BELOW).children(chips)
}

/* ------------------------------------------------------------- pretending */

/// The plans the person can pretend are out of quota. One that really is
/// says so and takes no press. None where no plan has a quota.
pub(super) fn pretend(
    s: &InWindow,
    pane: u64,
    names: &Names,
    page: &Page,
    view: &View,
) -> Option<El> {
    let p = &s.palette;
    let window = s.id();
    let on = is_on(s, window);
    let plans = rules::pretends(page, names);
    if plans.is_empty() {
        return None;
    }
    let chips = plans.into_iter().map(|plan| {
        let out = plan.really || view.out_of_quota.contains(&plan.plan);
        let mark = out.then(|| icon(&icons::CHECK, CHIP_MARK, p.danger).a11y_hidden());
        let face = chip(&plan.words, mark, out, p)
            .role("checkbox")
            .checked(out);
        let key = part_key(pane, &plan_part(&plan.plan));
        if plan.really {
            return face.key(key).disabled(true);
        }
        if !on {
            return off(face.key(key));
        }
        pressed(face, key, move |s: &mut App| {
            change(s, window, |view| {
                let out = &mut view.out_of_quota;
                match out.iter().position(|each| *each == plan.plan) {
                    Some(at) => drop(out.remove(at)),
                    None => out.push(plan.plan.clone()),
                }
            });
        })
    });
    Some(
        col()
            .w_full()
            .min_w(0.)
            .gap(S8)
            .role("group")
            .label(words::PRETEND)
            .child(wrapping(words::PRETEND, STRONG, p.ink).a11y_hidden())
            .child(chips_row().children(chips)),
    )
}

/* ------------------------------------------------------------- small buttons */

fn chips_row() -> El {
    row().w_full().min_w(0.).gaps(S6, S6).flex_wrap()
}

/// A small round button, or one of a panel's seats, with `mark` before its
/// words. `out` is for a plan that counts as out of quota.
pub(super) fn chip(said: &str, mark: Option<El>, out: bool, p: &Palette) -> El {
    let (ground, edge, ink) = if out {
        (
            p.danger.alpha(OUT_GROUND),
            p.danger.alpha(OUT_EDGE),
            p.danger,
        )
    } else {
        (p.raised, p.control_rule, p.ink)
    };
    row()
        .label(said)
        .min_w(0.)
        .shrink()
        .min_h(CONTROL_REGULAR)
        .gap(S6)
        .center_y()
        .px(CHIP_PAD_X)
        .py(CHIP_PAD_Y)
        .radius(pill(CONTROL_REGULAR))
        .fill(ground)
        .border(1., edge)
        .border_layout()
        .children(mark)
        .child(wrapping(said, SMALL, ink).shrink().a11y_hidden())
}

fn pressed(face: El, key: String, press: impl Fn(&mut App) + 'static) -> El {
    let face = face
        .focusable(true)
        .focus_on_press()
        .cursor(Cursor::Pointer);
    fields::activate(face, key, move |s, _| press(s))
}
