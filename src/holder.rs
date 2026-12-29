//! Lays out a page's splits, groups and panes inside the window frame, and
//! puts resize handles in the gaps between panes.
//!
//! A split is a flex row or column. A child with a fixed size keeps it; the
//! others share the rest by their shares, so the view fits any window
//! without measuring it first. A drag of a gap needs real sizes: each split
//! reports where it was drawn, and the drag works from that.

use crate::views::NodeView as _;

use rune::{Color, Cursor, El, Phase, Tx, col, el, row};

use alfonso_core::views::{
    Direction, Dragged, GROUP_HEADER, GROUP_MARGIN, HEADER_BAND, Landing, Least,
    PANE_HEADER as HEAD, PageDrag, PageInfo as _,
};
use alfonso_core::window_keys;

use crate::chat::chat_ref::ChatRef;
use crate::chat::subject::Subject;
use crate::icons;
use crate::panes::Drawn;
use crate::shell::{PANE_INSET, VIEW_INSET};
use crate::source::quick_sessions::area::{self, visit::At, visit::Visit};
use crate::state::window::SplitAt;
use crate::state::{App, GapDrag, InWindow};
use crate::ui::scale::{CONTROL_SMALL, RADIUS_PANEL, S2, S4, S6, S8, S10, S12};
use crate::ui::{self, SEMIBOLD, avatar, badge, icon, label};
use crate::views::{Axis, Child, Component, Extent, Node, drag_gap, fitted};

/// How far a pane header's content starts from its left and right edges.
const GUTTER: f32 = 14.;
/// A pane's tabs: the words' size, the rule under the tab that shows, the
/// room between words and rule, and between one tab and the next.
const TAB_SIZE: f32 = 13.;
const TAB_RULE: f32 = 2.;
const TAB_RULE_GAP: f32 = S2;
const TAB_GAP: f32 = S12;
/// The corner radius of a pane.
const RADIUS: f32 = RADIUS_PANEL;

/// Whose panes are drawn: those of the page the window shows, each about the
/// Alfonso of the group it sits in, or those of the window's visit to a quick
/// session, which stands over the page and is about no Alfonso.
#[derive(Clone, Copy)]
enum Panes<'a> {
    Page,
    Visit(&'a Visit),
}

impl Panes<'_> {
    /// What the window keeps of the split at `path` of these panes under.
    fn split_at(self, path: &str) -> SplitAt {
        let space = match self {
            Self::Page => None,
            Self::Visit(visit) => Some(visit.space()),
        };
        (space, path.to_owned())
    }
}

/// The view showing, in the room beside the rail.
pub fn view(s: &InWindow) -> El {
    if let Some(visit) = area::visit(s, s.id()) {
        return session(s, visit);
    }
    let (root, path, framed) = s.drawn_tree();
    // A pane that left the view takes its chat rows' picture wants with it.
    crate::chat::files::keep_drawn(s, s.id(), Some(root));
    let subject = s
        .zoom()
        .pane
        .and_then(|pane| s.view().root.pane_subject(pane))
        .map(|(_, agent)| agent);
    // Every pane keeps its least size, scaled down evenly only where the
    // view, as last drawn, is smaller than the whole page needs.
    let least = Least::new(root, framed, &all, s.window().layout.room);
    let panes = node(s, root, &path, subject, &least, &mut 0, Panes::Page);
    room(s, panes)
}

/// A quick session, in the panes its visit took from the page under it.
fn session(s: &InWindow, visit: &Visit) -> El {
    let root = visit.tree();
    // The page under the session is not drawn, so none of its rows wants a
    // picture read.
    crate::chat::files::keep_drawn(s, s.id(), Some(root));
    // The pane whose header names the session keeps room for that header.
    let least = Least::for_quick(root, visit.named_in(), &all, s.window().layout.room);
    let panes = node(s, root, "v", None, &least, &mut 0, Panes::Visit(visit));
    room(s, panes)
}

/// The room beside the rail, measured, with `panes` filling it.
fn room(s: &InWindow, panes: El) -> El {
    let window = s.id();
    el().key("view")
        .grow(1.)
        .shrink()
        .h_full()
        .pr(VIEW_INSET)
        .on_drawn_layout(move |s: &mut App, [_, _, w, h]| {
            if let Some(drawn) = s.windows.live_mut(window) {
                drawn.layout.room = [(w - VIEW_INSET).max(0.), h];
            }
        })
        .child(panes)
}

/// Every node of a page shows in the window: none is laid out at no size.
fn all(_: &Node, _: Option<&str>) -> bool {
    true
}

// A component is an enum variant with no payload. Hash the variants, in tab
// order, without changing the shared type or allocating a second tab list.
struct PaneKinds<'a>(Component, &'a [Component]);

impl std::hash::Hash for PaneKinds<'_> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::mem::discriminant(&self.0).hash(state);
        self.1.len().hash(state);
        for tab in self.1 {
            std::mem::discriminant(tab).hash(state);
        }
    }
}

fn node(
    s: &InWindow,
    node: &Node,
    path: &str,
    agent: Option<&str>,
    least: &Least,
    at: &mut usize,
    panes: Panes,
) -> El {
    match node {
        Node::Pane {
            id,
            component,
            tabs,
            ..
        } if let Panes::Visit(visit) = panes => {
            let key = pane_key(*id);
            let drawn_as = (
                visit.at(),
                *id,
                PaneKinds(*component, tabs),
                visit.named_in() == *id,
            );
            rune::memo::region_with(&key, drawn_as, || {
                #[cfg(test)]
                crate::screen_tests::pane_cells::built(*id, *component);
                pane(s, *id, *component, tabs, None, None, false, panes).key(&key)
            })
            .key(format!("pane-inset-{id}"))
        }
        Node::Pane {
            id,
            component,
            tabs,
            ..
        } => {
            let letter = s
                .window()
                .pane_letters
                .then(|| window_keys::pane_letter(*at));
            let can_drag = s.view().is_page() && s.zoom().pane.is_none();
            *at += 1;
            let key = pane_key(*id);
            rune::memo::region_with(
                &key,
                (
                    &s.view().id,
                    *id,
                    PaneKinds(*component, tabs),
                    agent,
                    letter,
                    can_drag,
                ),
                || {
                    #[cfg(test)]
                    crate::screen_tests::pane_cells::built(*id, *component);
                    #[cfg(test)]
                    let _reads = crate::screen_tests::arrivals::region(&key);
                    // Rune's debug comparison sees the uncached root before the
                    // region assigns its key. Give both roots the same key.
                    pane(s, *id, *component, tabs, agent, letter, can_drag, panes).key(&key)
                },
            )
            // Layout reads and focus still address the sheet inside the inset.
            .key(format!("pane-inset-{id}"))
        }
        Node::Group {
            id,
            agent: named,
            root,
        } => {
            let path = format!("{path}.g");
            let body = self::node(s, root, &path, Some(named), least, at, panes);
            if least.framed() {
                group(s, *id, named, body)
            } else {
                body
            }
        }
        Node::Split { axis, children } => split(s, *axis, children, path, agent, least, at, panes),
    }
}

#[allow(clippy::too_many_arguments)]
fn split(
    s: &InWindow,
    axis: Axis,
    children: &[Child],
    path: &str,
    agent: Option<&str>,
    least: &Least,
    at: &mut usize,
    panes: Panes,
) -> El {
    let shares: f32 = children
        .iter()
        .map(|c| if let Extent::Fr(f) = c.size { f } else { 0. })
        .sum();
    let lengths = least.lengths(children, axis, agent);
    let watched = panes.split_at(path);
    let window = s.id();
    let mut split = match axis {
        Axis::Row => row(),
        Axis::Column => col(),
    }
    .key(format!("split-{path}"))
    .w_full()
    .h_full()
    .min_w(0.)
    .min_h(0.)
    // What a drag and the resize keys start from.
    .on_drawn_layout(move |s: &mut App, rect| {
        if let Some(drawn) = s.windows.live_mut(window) {
            drawn.split_rects.insert(watched.clone(), rect);
        }
    });
    for (index, child) in children.iter().enumerate() {
        if index > 0 {
            split = split.child(gap(s, axis, path, index - 1, panes));
        }
        let path = format!("{path}.{index}");
        let inner = node(s, &child.node, &path, agent, least, at, panes);
        // A cell is never smaller than its content unless told so, and a
        // pane's content can be any size.
        let cell = el().min_w(0.).min_h(0.);
        // Shares are scaled to add up to 100: flex gives out only part of
        // the room when the grow factors add up to less than 1.
        let grow = |share: f32| {
            if shares > 0. {
                share / shares * 100.
            } else {
                1.
            }
        };
        // No cell is laid out below its least length along the split: a
        // share that would give less takes its least and the other shares
        // give the room, and a fixed size below it is raised to it. A fixed
        // size above it gives way only when the shares can't. Core's
        // `fitted` shares a split the same way, for the sizes a drag and
        // the resize keys start from.
        let least = lengths[index];
        let cell = match (axis, child.size) {
            (Axis::Row, Extent::Px(points)) => cell.w(points).min_w(least).shrink().h_full(),
            (Axis::Row, Extent::Fr(share)) => cell.w(0.).min_w(least).grow(grow(share)).h_full(),
            (Axis::Column, Extent::Px(points)) => cell.h(points).min_h(least).shrink().w_full(),
            (Axis::Column, Extent::Fr(share)) => cell.h(0.).min_h(least).grow(grow(share)).w_full(),
        };
        split = split.child(cell.child(inner));
    }
    split
}

/// The gap after child `at` of the split at `path`: nothing to see until the
/// pointer reaches it, then a short grip in its middle, and a drag moves it.
/// It takes no room of its own: the panes' insets are the gap, and this lies
/// over them.
fn gap(s: &InWindow, axis: Axis, path: &str, at: usize, panes: Panes) -> El {
    let p = &s.palette;
    let here = (panes.split_at(path), at);
    let held = match panes {
        Panes::Page => s
            .window()
            .pages
            .gap_drag
            .as_ref()
            .is_some_and(|drag| drag.drag.path == path && drag.drag.at == at),
        Panes::Visit(visit) => visit.held_gap() == Some((path, at)),
    };
    let hot = held || s.window().gap_hover.as_ref() == Some(&here);
    let grip = el()
        .radius(2.)
        .fill(if hot { p.ink_4 } else { Color::TRANSPARENT });
    let grip = match axis {
        Axis::Row => grip.size(2., 36.),
        Axis::Column => grip.size(36., 2.),
    };
    let (hovered, dragged) = (here, (path.to_string(), at));
    let drawn_at = match panes {
        Panes::Page => None,
        Panes::Visit(visit) => Some(visit.at()),
    };
    let window = s.id();
    let strip = row()
        .key(format!("gap-{path}-{at}"))
        .role("separator")
        .label("Resize the panes beside this gap")
        // While keys move between a session's panes, a drag here leaves the
        // keyboard on the pane they move on from.
        .preserve_focus_on_press(s.navigated_pane(s.id()).is_some())
        .center()
        .cursor(match axis {
            Axis::Row => Cursor::ResizeColumn,
            Axis::Column => Cursor::ResizeRow,
        })
        .child(grip)
        .on_hover_change(move |s: &mut App, over, _| {
            let window = s.windows.get_mut(window);
            if over {
                *window.gap_hover = Some(hovered.clone());
            } else if window.gap_hover.as_ref() == Some(&hovered) {
                *window.gap_hover = None;
            }
        })
        .on_drag(move |s: &mut App, drag, tx| match drawn_at {
            Some(at) => session_gap_drag(s, axis, &dragged, at, drag, tx),
            None => gap_drag(s, axis, &dragged, drag, tx),
        });
    let reach = PANE_INSET * 2.;
    match axis {
        Axis::Row => el()
            .w(0.)
            .h_full()
            .child(strip.absolute(-PANE_INSET, 0.).w(reach).h_full()),
        Axis::Column => el()
            .h(0.)
            .w_full()
            .child(strip.absolute(0., -PANE_INSET).h(reach).w_full()),
    }
}

/// A drag of the gap after child `at` of the split at `path`. It moves the
/// gap on the shared page as it goes, so every window sees the panes take
/// their new sizes; a change to the page's shape from another window ends
/// it, and the rest of it then moves nothing.
fn gap_drag(s: &mut App, axis: Axis, (path, at): &(String, usize), drag: &rune::Drag, tx: &mut Tx) {
    let key = tx.window_key();
    let page = s.windows.get(key).pages.shown.clone();
    if drag.phase == Phase::Down {
        // The sizes the split's children have now, from where the
        // split was last drawn, and the least each may be dragged to.
        let split = Panes::Page.split_at(path);
        let Some(rect) = s.windows.get(key).split_rects.get(&split) else {
            return;
        };
        let length = if axis == Axis::Row { rect[2] } else { rect[3] };
        let shown = s.page_of(key);
        let Some((_, children)) = shown.root.split_at(path) else {
            return;
        };
        let least = s.least_lengths(key, path);
        let held = GapDrag {
            path: path.clone(),
            at: *at,
            sizes: fitted(children, &least, length),
            least,
            before: alfonso_core::views::LayoutSnapshot::new(shown),
        };
        s.windows.get_mut(key).pages.gap_drag = Some(PageDrag { page, drag: held });
        return;
    }
    let Some(held) = s
        .windows
        .get(key)
        .pages
        .gap_drag
        .as_ref()
        .filter(|held| held.page == page && held.drag.path == *path && held.drag.at == *at)
    else {
        return;
    };
    let (sizes, least) = (held.drag.sizes.clone(), held.drag.least.clone());
    let moved = s.page_of(key).root != held.drag.before.root;
    let by = if axis == Axis::Row { drag.dx } else { drag.dy };
    if drag.phase == Phase::Up && drag.cancelled() {
        if let Some(held) = s.windows.get_mut(key).pages.gap_drag.take() {
            // Back to the sizes the drag began with, keeping what the
            // panes show now.
            s.edit_page(key, &page, false, |shown| {
                shown.edit_root(|root| {
                    *root = held.drag.before.root.clone().showing_as(root);
                });
                Some(())
            });
        }
        return;
    }
    if by.abs() > 0. || moved {
        s.edit_page(key, &page, false, |shown| {
            shown.edit_root(|root| {
                let children = root.split_mut(path)?;
                drag_gap(children, &sizes, &least, *at, by);
                Some(())
            })
        });
    }
    if drag.phase == Phase::Up
        && let Some(held) = s.windows.get_mut(key).pages.gap_drag.take()
        && s.page_of(key).root != held.drag.before.root
    {
        crate::layout_mode::record(s, held, tx);
    }
}

/// A drag of the gap after child `at` of the split at `path` of a quick
/// session's panes, drawn at `drawn_at`. The sizes are this visit's alone:
/// the page under the session keeps its own. The drag goes on while other
/// windows change the page, until a change gives the session other panes,
/// which puts back the sizes it had and lets the rest of the drag go.
fn session_gap_drag(
    s: &mut App,
    axis: Axis,
    (path, at): &(String, usize),
    drawn_at: At,
    drag: &rune::Drag,
    tx: &mut Tx,
) {
    let window = s.windows.id_of(tx.window_key());
    if drag.phase == Phase::Down {
        let split = (Some(drawn_at.space()), path.clone());
        let Some(rect) = s.windows.get(window).split_rects.get(&split) else {
            return;
        };
        let length = if axis == Axis::Row { rect[2] } else { rect[3] };
        let least = s.least_lengths(window, path);
        let Some(sizes) = area::visit(s, window)
            .and_then(|visit| visit.tree().split_at(path))
            .map(|(_, children)| fitted(children, &least, length))
        else {
            return;
        };
        area::change(s, window, |visit| {
            visit.hold_gap(drawn_at, path, *at, sizes, least)
        });
        return;
    }
    let by = if axis == Axis::Row { drag.dx } else { drag.dy };
    let ends = drag.phase == Phase::Up;
    area::change(s, window, |visit| {
        let moved = !drag.cancelled() && visit.drag_gap(path, *at, by);
        let ended = ends && visit.drop_gap(path, *at, drag.cancelled());
        moved || ended
    });
    if ends {
        tx.instant();
    }
}

/// The key of pane `id`'s element, for moving the keyboard to it.
pub fn pane_key(id: u64) -> String {
    format!("pane-{id}")
}

/// A pane: its sheet and border, its header, and what it shows. `agent` is
/// the Alfonso of the group the pane sits in, if it sits in one, which a
/// pane's content is about. A component this app does not draw yet is its
/// header over an empty sheet. In a quick session's panes `agent` is none,
/// and nothing the pane does reaches the page under them.
#[allow(clippy::too_many_arguments)]
fn pane(
    s: &InWindow,
    id: u64,
    component: Component,
    tabs: &[Component],
    agent: Option<&str>,
    letter: Option<char>,
    can_drag: bool,
    panes: Panes,
) -> El {
    let p = &s.palette;
    let visit = match panes {
        Panes::Page => None,
        Panes::Visit(visit) => Some(visit),
    };
    // What a Chat pane's owner adds to its header, after the pane's own
    // title, count and controls. A quick session's name and actions stand in
    // another pane's header where that is the one to name it.
    let mut owner_label = None;
    let mut owner_trailing = None;
    let drawn = match agent.and_then(|agent| s.agent(agent)) {
        _ if component == Component::Empty => Some(Drawn {
            recessed: false,
            column: None,
            body: col()
                .w_full()
                .h_full()
                .center()
                .gap(S4)
                .child(label("This pane is empty.", 12.5, SEMIBOLD, p.ink_2))
                .child(label(
                    "Press r to pick what it shows.",
                    12.5,
                    ui::REGULAR,
                    p.ink_3,
                )),
            count: None,
            bare: false,
            trailing: None,
        }),
        None if component == Component::Chat
            && let Some(visit) = visit =>
        {
            let binding = crate::chat::quick::binding(visit, id);
            owner_label = binding.label(s);
            owner_trailing = binding.trailing(s);
            Some(Drawn {
                recessed: false,
                column: None,
                body: crate::chat::pane::quick_pane(s, id, &visit.shown.chat, &binding),
                count: None,
                bare: false,
                trailing: Some(crate::chat::detail::trailing(s, id, &binding)),
            })
        }
        None if let Some(visit) = visit => {
            if let Some((label, trailing)) = crate::chat::quick::header_parts(s, id) {
                owner_label = Some(label);
                owner_trailing = Some(trailing);
            }
            crate::panes::draw_quick(s, id, component, visit)
        }
        Some(agent) if component == Component::Chat => {
            let binding = crate::chat::binding::of(s.id(), id, &agent.id);
            owner_label = binding.label(s);
            owner_trailing = binding.trailing(s);
            Some(Drawn {
                recessed: false,
                column: None,
                body: crate::chat::pane::pane(s, id, agent, &binding),
                count: None,
                bare: false,
                trailing: Some(crate::chat::detail::trailing(s, id, &binding)),
            })
        }
        agent => crate::panes::draw(s, id, component, agent),
    };
    let Drawn {
        body,
        count,
        bare,
        trailing,
        recessed,
        column,
    } = drawn.unwrap_or(Drawn {
        recessed: false,
        column: None,
        body: el().grow(1.).min_h(0.),
        count: None,
        bare: false,
        trailing: None,
    });
    // A pane with its own caption still needs its tabs above the body, and
    // one that names a quick session the session's name and actions.
    let headed = !bare || tabs.contains(&component) || owner_label.is_some();
    let head = headed.then(|| {
        // A control at the header's end keeps the title's gutter, so its
        // edge lines up with the cards and rows of the body below it.
        let mut head = row().h(HEAD).px(GUTTER).gap(S8).center_y().child(title(
            s,
            id,
            component,
            heading(s, component),
            tabs,
            can_drag,
            visit.map(Visit::at),
        ));
        if let Some(count) = count {
            let count = match component {
                Component::Work => {
                    label(count, 10.5, SEMIBOLD, p.ink_3).key(format!("work-count-{id}"))
                }
                Component::RoomMembers => label(count, 10.5, SEMIBOLD, p.ink_3)
                    .min_w(0.)
                    .shrink()
                    .truncate(),
                _ => {
                    crate::ui::said_as_shown(label(count.clone(), 10.5, SEMIBOLD, p.ink_3), &count)
                }
            };
            head = head.child(count);
        }
        head = head.children(owner_label);
        if trailing.is_some() || owner_trailing.is_some() {
            head = head.child(el().grow(1.).min_w(0.));
            head = head.children(trailing).children(owner_trailing);
        }
        // Where the body keeps to a centred column, so does the header.
        match column {
            Some(width) => col()
                .w_full()
                .items_center()
                .child(head.w_full().max_w(width)),
            None => head,
        }
    });
    // The page's layout mode waits while a quick session covers it. While keys
    // move between the session's own panes, the one they are on is outlined as
    // layout mode outlines its focused pane.
    let layout = visit.is_none() && s.window().layout.on;
    let navigated = visit.is_some() && s.navigated_pane(s.id()) == Some(id);
    let focused = navigated || (layout && *s.window().focused_pane == Some(id));
    let border = match (layout, focused) {
        (_, true) => agent
            .and_then(|id| s.agent(id))
            .map_or(p.ink_3, |agent| ui::accent(Some(agent), p).color()),
        (true, false) => p.ink_4,
        _ => p.pane_rule,
    };
    let mut sheet = col()
        .key(pane_key(id))
        .role("group")
        .label(component.title())
        .focusable(true)
        // The product marks the pane in focus by its border and by naming it
        // in the status bar, never by a ring around it.
        .no_focus_ring()
        .w_full()
        .h_full()
        .radius(RADIUS)
        .fill(if recessed { p.recessed } else { p.sheet })
        .border(1., border)
        .border_layout()
        // A pane is a sheet lying on the window's ground: a hairline a
        // little darker than the ground and a faint shadow under it give
        // the sheet an edge that can be seen.
        .box_shadow(rune::Shadow {
            y: 1.,
            blur: 2.,
            color: p.shadow.alpha(0.04),
            ..rune::Shadow::default()
        })
        .clip_rounded(RADIUS)
        .on_secondary_press({
            let at = visit.map(Visit::at);
            move |s: &mut App, point, tx| match at {
                Some(at) => session_menu(s, id, at, point, tx),
                None => page_menu(s, id, point, tx),
            }
        })
        .on_focus_within_change({
            let on_page = visit.is_none();
            move |s: &mut App, on, tx| {
                if on_page {
                    s.pane_focus(tx.window_key(), id, on);
                } else if s.windows.has(tx.window_key()) {
                    area::pane_focus(s, tx.window_key(), id, on);
                }
                if on && tx.focus_visible() {
                    s.pointer_leads(tx.window_key(), false);
                }
            }
        });
    if layout && !focused {
        sheet = sheet.border_dash(4., 3.);
    }
    if can_drag {
        sheet = sheet.child(grip(id, component, tabs.is_empty()));
    }
    let mut sheet = sheet.children(head).child(body);
    if layout && let Some([w, h]) = crate::panes::room(id) {
        sheet = sheet.child(
            row().absolute(0., 6.).w_full().pr(S8).justify_end().child(
                row()
                    .key(format!("pane-size-{id}"))
                    .px(7.)
                    .py(3.)
                    .radius(6.)
                    .fill(p.ink_2)
                    .child(label(format!("{w:.0} × {h:.0}"), 10., SEMIBOLD, p.sheet)),
            ),
        );
    }
    // When focus comes back to the pane itself from a control inside it (a
    // chat's message box after Escape), the ring on the pane's picked row
    // shows only if a key brought it there, as Rune's focus ring would.
    let room = component == Component::Room;
    let window = s.id();
    let on_page = visit.is_none();
    sheet = sheet.on_focus_change(move |s: &mut App, focused, tx| {
        if !on_page && s.windows.has(window) {
            area::root_focus(s, window, id, focused);
            if !focused {
                crate::layout_mode::left_session_pane(s, window, tx);
            }
        }
        if focused {
            // A focus change without a ring does not imply a pointer press.
            if tx.focus_visible() {
                s.pointer_leads(window, false);
            }
        } else if room && let Some(own) = s.windows.live_mut(window) {
            // The room's link is the window's own; a window that has just
            // closed keeps none.
            own.panes.room_posts.drop_link(id);
        }
    });
    let reads = match visit {
        Some(visit) => Some(Subject::quick(&visit.shown.chat).key().to_owned()),
        None => agent.map(str::to_owned),
    };
    // While keys move between a session's panes, a screen reader is on the
    // pane itself, as the outline is, and not on its picked row.
    if component == Component::Chat
        && !navigated
        && let Some(ringed) = reads
            .and_then(|chat| s.chat_reader(s.id(), id, &chat))
            .and_then(crate::chat::pane::PaneChat::ringed)
    {
        sheet = sheet.active_descendant(ringed);
    }
    if let Some(letter) = letter {
        let tint = agent
            .and_then(|id| s.agent(id))
            .map_or(p.ink_3, |agent| ui::accent(Some(agent), p).color());
        sheet = sheet.child(
            row()
                .absolute(0., 0.)
                .w_full()
                .h_full()
                .center()
                .fill(p.sheet.alpha(0.74))
                .child(
                    row()
                        .key(format!("pane-letter-{id}"))
                        .px(11.)
                        .py(5.)
                        .center()
                        .radius(8.)
                        .fill(tint)
                        .child(label(letter.to_string(), 17., ui::BOLD, p.pane_letter_ink)),
                ),
        );
    }
    // A pane takes keys itself. The chat handler also checks that the pane,
    // not the message box or one of its controls, holds the keyboard.
    let chat = agent
        .filter(|_| component == Component::Chat)
        .map(|id| s.data.chat_at(id));
    let agent = agent.map(str::to_string);
    let session = visit.map(|visit| (visit.at(), visit.shown.chat.clone()));
    let sheet = sheet.on_key(move |s: &mut App, ev, tx| {
        // The pane's own Return and Space, for its picked row and to scroll,
        // act while the pane itself has the keyboard.
        if ui::presses_a_control(ev, tx) {
            return false;
        }
        if let Some((at, chat)) = &session {
            // The page's keys never act on a session's pane.
            if !area::visit(s, tx.window_key()).is_some_and(|visit| visit.at() == *at) {
                return false;
            }
            return if component == Component::Chat {
                crate::chat::pane::key(s, id, ChatRef::Quick(chat), ev, tx)
            } else {
                crate::panes::quick_key(s, id, component, (chat, *at), ev, tx)
            };
        }
        if let Some((shown, agent)) = chat.as_ref().zip(agent.as_deref())
            && s.data.chat_at(agent) != *shown
        {
            return false;
        }
        crate::panes::key(s, id, component, agent.as_deref(), ev, tx)
    });
    // Inset, so neighbouring panes keep a gap between them.
    let window = s.id();
    let inset = el().w_full().h_full().padding(PANE_INSET);
    // Where the page's panes were drawn is what a drag lands on.
    if on_page {
        inset.on_drawn_layout(move |s: &mut App, rect| {
            if let Some(drawn) = s.windows.live_mut(window) {
                drawn.layout.pane_rects.insert(id, rect);
            }
        })
    } else {
        inset
    }
    .child(sheet)
}

/// Opens the menu of the page's pane `id` where it was pressed.
fn page_menu(s: &mut App, id: u64, point: rune::PointerPress, tx: &mut Tx) {
    use crate::menu::{Item, Opened};
    use alfonso_core::menus::{self, PaneAction};
    let selected = crate::menu::selection(tx);
    let view = s.view_of(tx.window_key());
    let tabbed = view
        .root
        .pane_tabs(id)
        .is_some_and(|(_, tabs)| !tabs.is_empty());
    let rows = menus::pane(selected.is_some(), tabbed, !view.is_page());
    let page = s.view_of(tx.window_key()).id.clone();
    let menu = Opened::from_rows_at([point.x, point.y], "Pane commands", rows, |action| {
        let label = action.label();
        match action {
            PaneAction::Copy => Item::copy(label, selected.clone().expect("selected text")),
            _ => Item::action(label, move |s, tx| {
                crate::layout_mode::focus(s, id, tx);
                crate::layout_mode::pane_action(s, id, action, tx)
            }),
        }
    });
    // The rows act on this pane: an edit that takes it away closes them.
    if let Some(menu) = menu {
        menu.bound_to(page, Some(id)).show(s, tx);
    }
    if selected.is_some() {
        tx.clear_text_selection();
    }
}

/// What the menu of a quick session's pane calls zooming back out.
pub(crate) const RESTORE: &str = "Restore";

/// Opens the menu of pane `id` of a quick session, drawn at `at`: Copy where
/// words are selected, as in a page's pane, and the zoom, which is this
/// visit's own. The page's other pane commands would change the page.
fn session_menu(s: &mut App, id: u64, at: area::visit::At, point: rune::PointerPress, tx: &mut Tx) {
    use crate::menu::{Item, Opened};
    use alfonso_core::menus::{self, PaneAction, Row};
    let selected = crate::menu::selection(tx);
    let zoomed = area::visit(s, tx.window_key()).is_some_and(|visit| visit.zoomed() == Some(id));
    let rows = menus::pane(selected.is_some(), false, true)
        .into_iter()
        .chain([Row::Command(PaneAction::Zoom)]);
    let menu = Opened::from_rows_at([point.x, point.y], "Pane commands", rows, |action| {
        if action == PaneAction::Copy {
            return Item::copy(action.label(), selected.clone().expect("selected text"));
        }
        let label = if zoomed { RESTORE } else { action.label() };
        Item::action(label, move |s, tx| {
            if area::toggle_zoom(s, tx.window_key(), at, id) {
                crate::ui::focus(tx, pane_key(id));
                tx.instant();
            }
        })
    });
    if let Some(menu) = menu {
        menu.bound_to_visit(at).show(s, tx);
    }
    if selected.is_some() {
        tx.clear_text_selection();
    }
}

/// What a pane's header calls it: its component's title, except the
/// Catalog's side, which is headed by what it shows (a package or an MCP
/// server).
fn heading(s: &InWindow, component: Component) -> &'static str {
    match component {
        Component::Package => crate::panes::catalog::side::heading(s),
        _ => component.title(),
    }
}

/// The header band drags the pane without taking presses away from its tabs.
fn grip(pane: u64, component: Component, untabbed: bool) -> El {
    let title = if untabbed {
        component.title()
    } else {
        component.tab_title()
    };
    let source = Dragged {
        pane,
        tab: None,
        title,
    };
    el().key(format!("grip-{pane}"))
        .role("button")
        .label(format!("Move {title} pane"))
        .absolute(0., 0.)
        .w_full()
        .h(HEADER_BAND)
        .on_press(move |_: &mut App, tx: &mut Tx| crate::ui::focus(tx, pane_key(pane)))
        .on_drag(move |s: &mut App, event, tx| crate::layout_mode::drag(s, source, event, tx))
}

/// The prospective drop area and the chip that follows the pointer.
pub(crate) fn draw_drag(s: &InWindow, layer: &mut Vec<El>) {
    let Some(drag) = s
        .window()
        .pages
        .pane_drag
        .as_ref()
        .map(|drag| drag.drag)
        .filter(|drag| drag.moved)
        .or_else(|| s.window().layout.scene_drag(s, s.id()))
    else {
        return;
    };
    let p = &s.palette;
    if let Some((pane, landing)) = drag.target
        && let Some(&[mut x, mut y, mut w, mut h]) = s.window().layout.pane_rects.get(&pane)
    {
        match landing {
            Landing::Tab => {}
            Landing::Beside(Direction::Left) => w /= 2.,
            Landing::Beside(Direction::Right) => {
                w /= 2.;
                x += w;
            }
            Landing::Beside(Direction::Up) => h /= 2.,
            Landing::Beside(Direction::Down) => {
                h /= 2.;
                y += h;
            }
        }
        layer.push(
            el().key("pane-drop-target")
                .a11y_hidden()
                .absolute(x + PANE_INSET, y + PANE_INSET)
                .size((w - 2. * PANE_INSET).max(0.), (h - 2. * PANE_INSET).max(0.))
                .radius(RADIUS)
                .fill(p.neutral_wash)
                .border(1., p.neutral_rule)
                .border_layout(),
        );
    }
    let [x, y] = drag.point;
    layer.push(
        row()
            .key("pane-drag-chip")
            .a11y_hidden()
            .absolute(x + 10., y + 10.)
            .px(S10)
            .py(5.)
            .radius(7.)
            .fill(p.sheet)
            .border(1., p.neutral_rule)
            .border_layout()
            .shadow(3., 8., p.shadow.alpha(0.15))
            .child(label(
                drag.source.title.to_uppercase(),
                11.,
                SEMIBOLD,
                p.ink_2,
            )),
    );
}

/// What a pane's header leads with: its component's title in small
/// capitals, or for a pane with tabs, one tab for each component it switches
/// between. The tab showing is in ink over a rule; the others are quieter. A
/// press on one shows it in this pane. In a pane too narrow for every name,
/// the others are cut short and the one showing keeps its whole name, so the
/// header always says what the pane holds. `visit` is set for a quick
/// session's pane, whose tabs are picked for its visit and never on the page.
fn title(
    s: &App,
    pane: u64,
    component: Component,
    heading: &str,
    tabs: &[Component],
    can_drag: bool,
    visit: Option<area::visit::At>,
) -> El {
    let p = &s.palette;
    if !tabs.contains(&component) {
        return label(heading.to_uppercase(), 10.5, SEMIBOLD, p.ink_3)
            .min_w(0.)
            .shrink()
            .truncate();
    }
    row()
        .key(format!("tabs-{pane}"))
        .role("tablist")
        .label("What this pane shows")
        .focus_group()
        .min_w(0.)
        .shrink()
        .gap(TAB_GAP)
        .center_y()
        .children(tabs.iter().map(|&tab| {
            let on = tab == component;
            let words = label(
                tab.tab_title(),
                TAB_SIZE,
                if on { ui::MEDIUM } else { ui::REGULAR },
                if on { p.ink } else { p.ink_3 },
            );
            let narrows = |part: El| {
                if on { part } else { part.min_w(0.).shrink() }
            };
            // The words and the rule are one tab to a screen reader, which
            // hears the tab's own label.
            let title = col()
                .gap(TAB_RULE_GAP)
                .child(narrows(words.truncate()).a11y_hidden())
                .child(
                    el().w_full()
                        .h(TAB_RULE)
                        .fill(if on { p.ink } else { Color::TRANSPARENT })
                        .a11y_hidden(),
                )
                .key(format!("tab-{pane}-{}", tab.tab_title().to_lowercase()))
                .role("tab")
                .label(tab.tab_title())
                .focusable(true)
                .focus_selected(on)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut App, tx: &mut Tx| pick_tab(s, pane, tab, visit, tx));
            drag_tab(narrows(title), pane, tab, can_drag)
        }))
}

fn pick_tab(s: &mut App, pane: u64, tab: Component, visit: Option<area::visit::At>, tx: &mut Tx) {
    let picked = match visit {
        Some(at) => area::pick_tab(s, tx.window_key(), at, pane, tab),
        None => s.show_tab(tx.window_key(), pane, tab),
    };
    if picked {
        s.wake_for_poll();
        crate::ui::focus(tx, pane_key(pane));
    }
}

fn drag_tab(title: El, pane: u64, tab: Component, can_drag: bool) -> El {
    if can_drag {
        title.on_drag(move |s: &mut App, event, tx| {
            crate::layout_mode::drag(
                s,
                Dragged {
                    pane,
                    tab: Some(tab),
                    title: tab.tab_title(),
                },
                event,
                tx,
            )
        })
    } else {
        title
    }
}

/// Group `id`, about `agent`, around `body`: a header naming its Alfonso
/// over a faint wash of the Alfonso's colour, so what belongs together shows.
fn group(s: &InWindow, id: u64, agent: &str, body: El) -> El {
    let p = &s.palette;
    let alfonso = s.agent(agent);
    let tint = ui::accent(alfonso, p);
    let current = s.focused_group() == Some(id);
    let needs = s.agent_model(agent).needs();
    let name = alfonso.map_or_else(|| "This Fonso".to_string(), |a| a.name.clone());
    let mut header = row()
        .h(GROUP_HEADER)
        .px(S6)
        .gap(7.)
        .center_y()
        .min_w(0.)
        .shrink()
        .role("button")
        .label(name.clone())
        .on_press(move |s: &mut App, tx: &mut Tx| {
            if let Some(pane) =
                alfonso_core::views::group_focus(&s.view_of(tx.window_key()).root, id)
            {
                crate::ui::focus(tx, pane_key(pane));
            }
        });
    if let Some(alfonso) = alfonso {
        header = header.child(avatar(s, alfonso, 18.));
    }
    header = header.child(
        label(
            name.clone(),
            12.5,
            SEMIBOLD,
            if current { p.ink } else { p.ink_2 },
        )
        .min_w(0.)
        .shrink()
        .truncate(),
    );
    if needs > 0 {
        header = header.child(badge(needs, p));
    }
    let close = if s.zoom().group == Some(id) {
        row()
            .key(format!("group-all-{id}"))
            .role("button")
            .label("All groups")
            .focusable(true)
            .h(CONTROL_SMALL)
            .px(7.)
            .center_y()
            .radius(7.)
            .hover(p.sheet.alpha(0.75))
            .on_press(crate::layout_mode::show_all_groups)
            .child(label("All groups", 11., SEMIBOLD, p.ink_3))
    } else {
        row()
            .key(format!("group-close-{id}"))
            .role("button")
            .label(format!("Remove {name} from this view"))
            .focusable(true)
            .size(24., 24.)
            .center()
            .radius(7.)
            .hover(p.sheet.alpha(0.75))
            // Shown for the focused group only, so a row of headers stays quiet.
            .opacity(if current { 1. } else { 0. })
            .on_press(move |s: &mut App, tx: &mut Tx| crate::layout_mode::remove_group(s, id, tx))
            .child(icon(&icons::X, 13., p.ink_3))
    };
    let header = header.child(el().grow(1.)).child(close);
    // A margin around the wash keeps neighbouring groups apart.
    el().w_full().h_full().padding(GROUP_MARGIN).child(
        col()
            .key(format!("group-{id}"))
            .w_full()
            .h_full()
            .radius(14.)
            .fill(p.layout_group_wash(tint))
            .child(header)
            .child(el().grow(1.).min_h(0.).w_full().child(body)),
    )
}
