//! The slider for the score that counts as a difficulty of 100. The pointer
//! drags it and is drawn to the marked models; the keyboard and a screen
//! reader set the exact score, so they can step off a mark.
//!
//! It keeps taking input while routing works out an earlier value, and shows
//! the last one asked for. A drag belongs to the page's draft from the press
//! to the release ([`presses::start_drag`]), and Escape or a lost pointer
//! takes back what it did.

use std::f32::consts::FRAC_PI_2;
use std::rc::Rc;

use alfonso_core::panes::settings::routing_page::draft::{By, Control, DragId, Slider};
use alfonso_core::panes::settings::routing_page::tasks::{Dial, Step};
use alfonso_core::panes::settings::routing_page::words;
use alfonso_core::wire::routing_page::{AskedChange, Change, Number};
use rune::{Drag, El, Key, KeyEvent, Mods, Phase, Tx, el};

use super::super::{part_key, unpressable};
use crate::panes::settings::{views, views_mut};
use crate::source::routing_page::presses;
use crate::state::{App, InWindow, WindowId};
use crate::ui::scale::{RADIUS_CHIP, pill};

/// The slider, by its part of the page's keys, and its thumb.
pub(super) const SLIDER: &str = "scale-slider";
pub(super) const THUMB: &str = "scale-thumb";

/// How high the slider is, its track with it, and its round thumb.
const HEIGHT: f32 = 26.;
const TRACK: f32 = 6.;
pub(super) const THUMB_SIZE: f32 = 20.;
const THUMB_RING: f32 = 2.;
/// How strong the track's green and its orange are.
const TRACK_LOW: f32 = 0.17;
const TRACK_HIGH: f32 = 0.2;
const SHADOW_Y: f32 = 1.;
const SHADOW_BLUR: f32 = 3.;
const SHADOW: f32 = 0.2;
/// How strong the slider is while it can't be moved.
pub(super) const OFF: f32 = 0.55;

/// A drag under way in one window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Dragging {
    id: DragId,
    /// The last value it asked for. None while the pointer has only been
    /// pressed on the thumb.
    value: Option<Number>,
}

/// Whether the slider can be moved, and whether its value still waits for
/// routing's answer.
#[derive(Clone, Copy)]
pub(super) struct Look {
    pub live: bool,
    pub pending: bool,
}

/// The score that counts as 100 in window `window`, as last asked for, and
/// whether routing has yet to answer that. The score is None where 100
/// follows the strongest model. None at all before the page was read.
fn top_score(s: &App, window: WindowId) -> Option<(Option<Number>, bool)> {
    let draft = s.data.routing_page.draft();
    let served = draft.page()?.quality_scale.top_score.value;
    let waits = draft.pending(&Control::QualityScale).and_then(asked_score);
    // The window's own thumb follows its pointer, whatever another window
    // asks for meanwhile. When neither a request nor the page has the
    // drag's value, it was dropped, and what the page shows counts.
    let dragged = dragging(s, window)
        .and_then(|drag| drag.value)
        .filter(|value| waits.is_some() || served == Some(*value));
    Some(match dragged {
        Some(value) => (Some(value), false),
        None => (waits.unwrap_or(served), waits.is_some()),
    })
}

/// The score `change` sets, if it is about the scale. The score itself is
/// None for following the strongest model.
fn asked_score(change: &AskedChange) -> Option<Option<Number>> {
    match change {
        AskedChange::Own(Change::QualityScale { top_score }) => Some(*top_score),
        AskedChange::Own(_) => None,
        AskedChange::Suggested(offered) => offered.top_score().map(Some),
    }
}

/// The score a top score of `top` comes to now.
fn score_of(s: &App, dial: &Dial, top: Option<Number>) -> Number {
    let page = s.data.routing_page.draft().page();
    let strongest = page.and_then(|page| page.quality_scale.strongest_score);
    top.or(strongest).unwrap_or(dial.shown)
}

/// The score the slider stands at in window `window` at this moment.
fn score(s: &App, window: WindowId, dial: &Dial) -> Number {
    top_score(s, window).map_or(dial.shown, |(top, _)| score_of(s, dial, top))
}

/// `dial` with the value last asked for in place of the one routing served,
/// and whether that value has no answer yet.
pub(super) fn standing(s: &App, window: WindowId, mut dial: Dial) -> (Dial, bool) {
    let Some((top, pending)) = top_score(s, window) else {
        return (dial, false);
    };
    dial.shown = score_of(s, &dial, top);
    dial.follows = top.is_none();
    dial.about = if dial.follows {
        words::SCALE_MOVES
    } else {
        words::SCALE_STAYS
    };
    for mark in &mut dial.marks {
        mark.on = mark.score == dial.shown;
    }
    (dial, pending)
}

/// How far along the scale `score` stands, from 0 to 1.
pub(super) fn along(dial: &Dial, score: Number) -> f32 {
    let (min, max) = (dial.min.get(), dial.max.get());
    if max <= min {
        return 0.;
    }
    (((score.get() - min) / (max - min)) as f32).clamp(0., 1.)
}

/// The slider over a track `track` wide. The thumb's middle stands exactly
/// at its score, so at either end half of it reaches past the track, and the
/// slider is wider than its track by the thumb.
pub(super) fn slider(s: &InWindow, pane: u64, dial: &Dial, track: f32, look: Look) -> El {
    let p = &s.palette;
    let key = part_key(pane, SLIDER);
    let on = dial.marks.iter().find(|mark| mark.on);
    let line = el()
        .absolute(THUMB_SIZE / 2., (HEIGHT - TRACK) / 2.)
        .w(track)
        .h(TRACK)
        .radius(pill(TRACK))
        .fill(p.raised)
        .linear_gradient(
            FRAC_PI_2,
            [
                (0., p.hues.green.color().alpha(TRACK_LOW)),
                (1., p.ask_mark.alpha(TRACK_HIGH)),
            ],
        );
    let thumb = el()
        .key(part_key(pane, THUMB))
        .absolute(along(dial, dial.shown) * track, (HEIGHT - THUMB_SIZE) / 2.)
        .size(THUMB_SIZE, THUMB_SIZE)
        .radius(pill(THUMB_SIZE))
        .fill(p.raised)
        .border(THUMB_RING, if look.pending { p.ink_4 } else { p.ink })
        .border_layout()
        .shadow(SHADOW_Y, SHADOW_BLUR, p.shadow.alpha(SHADOW));
    let mut face = el()
        .key(key.clone())
        .w_full()
        .h(HEIGHT)
        .radius(RADIUS_CHIP)
        .role("slider")
        .label(words::SCALE_SPOKEN)
        .range_value(dial.shown.get(), dial.min.get(), dial.max.get())
        .range_step(1.)
        .a11y_value(on.map_or_else(|| dial.shown.to_string(), |mark| mark.spoken.clone()))
        .child(line.a11y_hidden())
        .child(thumb.a11y_hidden());
    let dial = Rc::new(dial.clone());
    // A drag under way ends at the release even if the page takes no more
    // changes by then. Turned off or without its handler, the slider would
    // lose the pointer, and that takes the drag back.
    let held = dragging(s, s.id()).is_some();
    if look.live || held {
        let dial = dial.clone();
        face = face.on_drag(move |s: &mut App, drag: &mut Drag, tx| pointer(s, &dial, drag, tx));
    }
    if !look.live {
        return unpressable(face, dial.locked.is_some() && !held).opacity(OFF);
    }
    let (stepped, limited, far) = (dial.clone(), dial.clone(), dial.clone());
    face.focusable(true)
        .focus_on_press()
        // An arrow is one step, a page key ten.
        .on_step(move |s: &mut App, by, tx| {
            let step = match by {
                ..=-10 => Step::FarLess,
                -9..=-1 => Step::Less,
                0 => return,
                1..=9 => Step::More,
                10.. => Step::FarMore,
            };
            press_step(s, &stepped, step, tx);
        })
        .on_step_limit(move |s: &mut App, most, tx| {
            let step = if most { Step::Most } else { Step::Least };
            press_step(s, &limited, step, tx);
        })
        .on_set_value(move |s: &mut App, to, tx| set(s, &dial, dial.exact(to), tx))
        // The handlers above never get a key pressed together with Shift.
        .on_key(move |s: &mut App, event: &KeyEvent, tx| {
            let shift = Mods {
                shift: true,
                ..Mods::default()
            };
            let step = match event.key {
                Key::Left | Key::Down => Step::FarLess,
                Key::Right | Key::Up => Step::FarMore,
                _ => return false,
            };
            let ours = event.mods == shift && tx.focused() == Some(&key);
            if ours {
                press_step(s, &far, step, tx);
            }
            ours
        })
}

fn press_step(s: &mut App, dial: &Dial, step: Step, tx: &Tx) {
    let from = score(s, s.windows.id_of(tx.window_key()), dial);
    set(s, dial, dial.stepped(from, step), tx);
}

/// Asks for exactly the score `to`, for a key or a screen reader. At an end
/// of the scale a key that leads no further asks for nothing.
fn set(s: &mut App, dial: &Dial, to: Number, tx: &Tx) {
    let window = s.windows.id_of(tx.window_key());
    if to != score(s, window, dial) {
        presses::press(s, window, &AskedChange::Own(Dial::set(to)), By::Keys);
    }
}

fn pointer(s: &mut App, dial: &Dial, drag: &mut Drag, tx: &Tx) {
    let window = s.windows.id_of(tx.window_key());
    if !s.windows.has(window) {
        return;
    }
    let track = (drag.w - THUMB_SIZE).max(1.);
    let at = |x: f32| {
        let along = f64::from((x - THUMB_SIZE / 2.) / track);
        dial.pointed(dial.min.get() + along * (dial.max.get() - dial.min.get()))
    };
    match drag.phase {
        Phase::Down => {
            give_up(s, window);
            let Some(id) = presses::start_drag(s, window, Slider::QualityScale) else {
                return;
            };
            keep(s, window, Some(Dragging { id, value: None }));
            // Pressed on the thumb, the pointer keeps its place on it and
            // moves nothing yet. Pressed beside it, the thumb comes to it.
            let thumb = THUMB_SIZE / 2. + along(dial, score(s, window, dial)) * track;
            let off = drag.x - thumb;
            if off.abs() <= THUMB_SIZE / 2. {
                drag.data = off;
            } else {
                drag.data = 0.;
                follow(s, window, dial, at(drag.x));
            }
        }
        Phase::Move => follow(s, window, dial, at(drag.x - drag.data)),
        Phase::Up if drag.cancelled() => give_up(s, window),
        Phase::Up => {
            follow(s, window, dial, at(drag.x - drag.data));
            let Some(ended) = taken(s, window) else {
                return;
            };
            match ended.value {
                Some(value) => presses::end_drag(s, window, ended.id, value),
                // A click on the thumb that never moved it leaves the score,
                // and whether 100 follows the strongest model, as it is.
                None => presses::undo_drag(s, window, ended.id),
            }
        }
    }
}

/// The drag under way in `window` comes to `value`.
fn follow(s: &mut App, window: WindowId, dial: &Dial, value: Number) {
    let Some(drag) = dragging(s, window) else {
        return;
    };
    let before = drag.value.unwrap_or_else(|| score(s, window, dial));
    if value != before {
        let moved = Dragging {
            value: Some(value),
            ..drag
        };
        keep(s, window, Some(moved));
        presses::drag_to(s, window, drag.id, value);
    }
}

/// Ends the drag under way in `window` and takes back what it did.
fn give_up(s: &mut App, window: WindowId) {
    if let Some(drag) = taken(s, window) {
        presses::undo_drag(s, window, drag.id);
    }
}

fn dragging(s: &App, window: WindowId) -> Option<Dragging> {
    views(s, window).routing_page.tasks.drag
}

fn keep(s: &mut App, window: WindowId, drag: Option<Dragging>) {
    if dragging(s, window) != drag {
        views_mut(s, window).routing_page.tasks.drag = drag;
    }
}

fn taken(s: &mut App, window: WindowId) -> Option<Dragging> {
    let drag = dragging(s, window);
    keep(s, window, None);
    drag
}
