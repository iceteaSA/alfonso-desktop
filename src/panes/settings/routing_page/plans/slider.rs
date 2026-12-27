//! The slider Automatic work on a plan's card. Its handle stands at the part
//! of each sign-in that automatic work may use, on the same scale as the
//! usage bars above it, and routing is asked for the other side of it: the
//! part that stays free.
//!
//! The pointer asks for each point it drags the handle to, so that the page
//! follows, and what it lets go at stays. Escape, or a lost pointer, takes
//! back everything the drag asked for ([`presses::undo_drag`]). Keys and a
//! screen reader ask for one point at a time.

use alfonso_core::panes::settings::routing_page::draft::{By, Control, DragId, Slider};
use alfonso_core::panes::settings::routing_page::plans::{self as rules, AutomaticWork};
use alfonso_core::panes::settings::routing_page::tasks::Step;
use alfonso_core::panes::settings::routing_page::words::{self, Names};
use alfonso_core::wire::routing_page::{AskedChange, Change, Number};
use rune::{Drag, El, Phase, Tx, el, row};

use super::super::super::{views, views_mut};
use super::super::part_key;
use super::{live, off, takes};
use crate::source::routing_page::presses;
use crate::state::{App, InWindow, WindowId};
use crate::ui::scale::RADIUS_CARD;

/// The slider's height, its track, and its handle with the ring round it.
const HEIGHT: f32 = 26.;
const TRACK: f32 = 6.;
const HANDLE: f32 = 20.;
const RING: f32 = 2.;
/// The handle's shadow.
const SHADOW_Y: f32 = 1.;
const SHADOW_BLUR: f32 = 3.;
const SHADOW: f32 = 0.2;
/// How far beside the handle the pointer still takes hold of it.
const SLOP: f32 = 2.;
/// How far the pointer moves a handle it took hold of before that is a
/// drag. A plain click on the handle leaves its value alone, which may
/// stand between two points.
const DRAGS: f32 = 2.;

/// A drag of a slider in one window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Dragged {
    id: DragId,
    /// Whether the handle follows the pointer yet.
    follows: bool,
}

/// The slider's key, after the pane's own part.
pub(super) fn part(plan: &str) -> String {
    format!("work-{plan}")
}

/// Where the handle of `plan`'s slider was last asked to stand, while
/// routing hasn't answered.
pub(super) fn asked(s: &App, plan: &str) -> Option<f64> {
    match super::asked(s, &Control::KeepFree(plan.to_owned()))? {
        Change::KeepFree { percent, .. } => Some(100. - percent.get()),
        _ => None,
    }
}

/// The slider of `plan`, with its handle at `at`.
pub(super) fn draw(s: &InWindow, pane: u64, plan: &str, work: &AutomaticWork, at: f64) -> El {
    let p = &s.palette;
    let half = HANDLE / 2.;
    let track = el()
        .pin(Some(half), Some((HEIGHT - TRACK) / 2.), Some(half), None)
        .h(TRACK)
        .radius(TRACK / 2.)
        .fill(p.sheet_3)
        .a11y_hidden();
    let handle = el()
        .absolute(-half, (HEIGHT - HANDLE) / 2.)
        .size(HANDLE, HANDLE)
        .radius(half)
        .fill(p.raised)
        .border(RING, p.ink)
        .border_layout()
        .shadow(SHADOW_Y, SHADOW_BLUR, p.shadow.alpha(SHADOW));
    let along = row()
        .pin(Some(half), Some(0.), Some(half), Some(0.))
        .a11y_hidden()
        .child(el().w_frac((at / 100.).clamp(0., 1.) as f32))
        .child(el().w(0.).h_full().child(handle));
    let (least, most) = work
        .limits
        .map_or((0., 100.), |(least, most)| (least.get(), most.get()));
    // It reaches past the bars' ends by half its handle, so that the
    // handle's middle stands on their scale.
    let face = el()
        .key(part_key(pane, &part(plan)))
        .pin(Some(-half), Some(0.), Some(-half), Some(0.))
        .role("slider")
        .label(&work.spoken)
        .range_value(at, least, most)
        .a11y_value(words::automatic_work(at))
        .busy(asked(s, plan).is_some())
        .radius(RADIUS_CARD)
        .child(track)
        .child(along);
    let moves = work.locked.is_none()
        && work
            .limits
            .is_some_and(|(least, _)| takes(s, &AskedChange::Own(work.set(least))));
    let face = if moves {
        keys(live(face), plan)
    } else {
        off(face, work.locked.is_some() || work.limits.is_none())
    };
    // A drag under way is still let go by the pointer when the page takes no
    // more changes: without this its end would count as a lost pointer.
    let dragged = views(s, s.id()).routing_page.plans.drag.is_some();
    let face = if moves || dragged {
        let plan = plan.to_owned();
        face.on_drag(move |s: &mut App, drag: &mut Drag, tx| pointer(s, drag, &plan, tx))
    } else {
        face
    };
    el().w_full().h(HEIGHT).child(face)
}

fn keys(face: El, plan: &str) -> El {
    let (one, end, set) = (plan.to_owned(), plan.to_owned(), plan.to_owned());
    face.on_step(move |s: &mut App, delta, tx| {
        let step = match delta {
            0 => return,
            ..-1 => Step::FarLess,
            -1 => Step::Less,
            1 => Step::More,
            _ => Step::FarMore,
        };
        ask(s, &one, tx, |work, at| work.stepped(at, step));
    })
    .on_step_limit(move |s: &mut App, most, tx| {
        let step = if most { Step::Most } else { Step::Least };
        ask(s, &end, tx, |work, at| work.stepped(at, step));
    })
    .on_set_value(move |s: &mut App, to, tx| {
        ask(s, &set, tx, |work, _| work.exact(to));
    })
}

/// Asks for the point `to` gives from where the handle stands now.
fn ask(s: &mut App, plan: &str, tx: &Tx, to: impl Fn(&AutomaticWork, f64) -> Option<Number>) {
    let Some((work, at)) = now(s, plan) else {
        return;
    };
    if let Some(to) = to(&work, at)
        && to.get() != at
    {
        let change = AskedChange::Own(work.set(to));
        presses::press(s, tx.window_key(), &change, By::Keys);
    }
}

/// The slider of `plan` as the page has it now, and where its handle
/// stands. The page may have changed since the slider was drawn.
fn now(s: &App, plan: &str) -> Option<(AutomaticWork, f64)> {
    let page = s.data.routing_page.draft().page()?;
    let cards = rules::cards(page, &Names::of(page), s.fleet_model().now, s.zone());
    let card = cards.into_iter().find(|card| card.plan == plan)?;
    let work = card.automatic_work?;
    let at = asked(s, plan).unwrap_or(work.stops_at);
    Some((work, at))
}

fn pointer(s: &mut App, drag: &mut Drag, plan: &str, tx: &Tx) {
    let window = s.windows.id_of(tx.window_key());
    match drag.phase {
        Phase::Down => {
            if let Some(old) = taken(s, window) {
                presses::undo_drag(s, window, old.id);
            }
            let Some((_, at)) = now(s, plan) else {
                return;
            };
            let slider = Slider::KeepFree(plan.to_owned());
            let Some(id) = presses::start_drag(s, window, slider) else {
                return;
            };
            let middle = HANDLE / 2. + (at / 100.) as f32 * travel(drag);
            let beside = drag.x - middle;
            // A press on the track brings the handle to the pointer. One on
            // the handle keeps the distance to its middle.
            let follows = beside.abs() > HANDLE / 2. + SLOP;
            drag.data = if follows { 0. } else { beside };
            keep(s, window, Some(Dragged { id, follows }));
            if follows {
                follow(s, window, drag, plan, id);
            }
        }
        Phase::Move => {
            let Some(dragged) = views(s, window).routing_page.plans.drag else {
                return;
            };
            if dragged.follows || drag.dx.abs() > DRAGS {
                let follows = true;
                keep(s, window, Some(Dragged { follows, ..dragged }));
                follow(s, window, drag, plan, dragged.id);
            }
        }
        Phase::Up => {
            let Some(Dragged { id, follows }) = taken(s, window) else {
                return;
            };
            let free = left_free(s, drag, plan).filter(|_| follows && !drag.cancelled());
            match free {
                Some(free) => presses::end_drag(s, window, id, free),
                None => presses::undo_drag(s, window, id),
            }
        }
    }
}

/// How far the handle's middle can go.
fn travel(drag: &Drag) -> f32 {
    (drag.w - HANDLE).max(1.)
}

/// The part that stays free with the handle under the pointer.
fn left_free(s: &App, drag: &Drag, plan: &str) -> Option<Number> {
    let (work, _) = now(s, plan)?;
    let at = (drag.x - drag.data - HANDLE / 2.) / travel(drag);
    let point = work.exact(f64::from(at.clamp(0., 1.)) * 100.)?;
    match work.set(point) {
        Change::KeepFree { percent, .. } => Some(percent),
        _ => None,
    }
}

fn follow(s: &mut App, window: WindowId, drag: &Drag, plan: &str, id: DragId) {
    if let Some(free) = left_free(s, drag, plan) {
        presses::drag_to(s, window, id, free);
    }
}

/// Notes the drag under way in `window`. A window has one pointer, so it
/// has one drag at most.
fn keep(s: &mut App, window: WindowId, drag: Option<Dragged>) {
    if s.windows.has(window) && views(s, window).routing_page.plans.drag != drag {
        views_mut(s, window).routing_page.plans.drag = drag;
    }
}

fn taken(s: &mut App, window: WindowId) -> Option<Dragged> {
    let drag = s
        .windows
        .has(window)
        .then(|| views(s, window).routing_page.plans.drag)
        .flatten();
    keep(s, window, None);
    drag
}
