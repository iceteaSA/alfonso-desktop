//! Window input for arranging the panes of a page. The shared views crate
//! edits the tree; the window moves focus, records undo and saves the result.
//!
//! A quick session stands over the page in panes of its own, which are never
//! saved and can't be split, joined or closed. `w` on one of those panes
//! starts a smaller mode there: arrows and Tab move between them, Shift and
//! an arrow moves the divider on that side, `z` zooms, and nothing of it
//! reaches the page or its layout mode ([`App::navigated_pane`]).

use std::collections::HashMap;
use std::time::Duration;

use alfonso_core::menus::{RailGroup, RailGroupAction, resolve_rail_group};
use alfonso_core::views::{
    self, Axis, Component, Direction, Dragged, Landing, LayoutLook, Least, Node, PageDrag,
    PageInfo as _, Places, Zoom,
};
use alfonso_core::window_keys;
use rune::{Drag, Key, KeyEvent, Mods, Phase, Tx};

use crate::holder::pane_key;
use crate::source::quick_sessions::area::{self, visit::At};
use crate::state::{App, Which, WindowId};
use crate::views::NodeView as _;

/// A window's layout mode and what it measured of the page it shows. Its
/// zooms, undo and pane drag are core's, in the window's own pages.
#[derive(Default)]
pub(crate) struct LayoutMode {
    pub on: bool,
    join: bool,
    pub room: [f32; 2],
    pub pane_rects: HashMap<u64, [f32; 4]>,
    scene_target: Option<(Dragged, u64)>,
    /// The quick session's panes the keys move between, as they stood when
    /// the person started that. Other panes in their place, or the same ones
    /// shown again by Back, are not these, so the mode never comes back.
    session: Option<At>,
}

#[derive(Clone, Copy)]
pub(crate) struct PaneDrag {
    pub source: Dragged,
    pub point: [f32; 2],
    pub target: Option<(u64, Landing)>,
    pub moved: bool,
}

impl LayoutMode {
    pub fn leave_view(&mut self) {
        self.join = false;
        self.pane_rects.clear();
    }

    /// The pane drag a scene set up in the window `which`, drawn as if the
    /// pointer were over its target.
    pub fn scene_drag(&self, s: &App, which: impl Which) -> Option<PaneDrag> {
        let (source, pane) = self.scene_target?;
        let [x, y, w, h] = *self.pane_rects.get(&pane)?;
        let point = [x + w * 0.85, y + h / 2.];
        Some(PaneDrag {
            source,
            point,
            target: landing_at(s, which, point)
                .filter(|&(pane, landing)| s.drop_fits(which, source, pane, landing)),
            moved: true,
        })
    }
}

impl App {
    /// The zoom of the page the window `which` shows.
    pub(crate) fn zoom_of(&self, which: impl Which) -> Zoom {
        let pages = &self.windows.get(which).pages;
        pages.zooms.get(&pages.shown).copied().unwrap_or_default()
    }

    /// The part of the page the window `which` shows that it draws: the
    /// whole tree, or the pane or group it zoomed to.
    pub(crate) fn drawn_tree(&self, which: impl Which) -> (&Node, String, bool) {
        let zoom = self.zoom_of(which);
        views::shown_tree(&self.view_of(which).root, zoom.pane, zoom.group)
    }

    pub(crate) fn shown_panes(&self, which: impl Which) -> Vec<(u64, Component)> {
        self.drawn_tree(which).0.panes()
    }

    /// The pane of the quick session in the window `which` that has the
    /// keyboard, while keys move between the session's panes instead of
    /// acting on that one.
    pub(crate) fn navigated_pane(&self, which: impl Which) -> Option<u64> {
        let at = self.windows.get(which).layout.session?;
        area::visit(self, which)
            .filter(|visit| visit.at() == at)?
            .rooted()
    }

    /// Where the panes the window `which` shows sit: its page's, or those of
    /// the quick session over it.
    pub(crate) fn layout_places(&self, which: impl Which) -> Places {
        let room = self.windows.get(which).layout.room;
        let look = LayoutLook {
            held: &|_| None,
            shown: &|_, _| true,
        };
        if let Some(visit) = area::visit(self, which) {
            return views::quick_pane_places(visit.tree(), visit.named_in(), room, &look);
        }
        let group = self.zoom_of(which).group;
        views::pane_places(&self.view_of(which).root, room, group, &look)
    }

    /// The least length along its axis of each child of the split at `path`
    /// in the panes the window `which` shows, as the window draws them now:
    /// the least a divider may drag it to.
    pub(crate) fn least_lengths(&self, which: impl Which, path: &str) -> Vec<f32> {
        let all = |_: &Node, _: Option<&str>| true;
        let room = self.windows.get(which).layout.room;
        if let Some(visit) = area::visit(self, which) {
            let least = Least::for_quick(visit.tree(), visit.named_in(), &all, room);
            return visit
                .tree()
                .split_at(path)
                .map(|(axis, children)| least.lengths(children, axis, None))
                .unwrap_or_default();
        }
        let (drawn, _, framed) = self.drawn_tree(which);
        let least = Least::new(drawn, framed, &all, room);
        self.view_of(which)
            .root
            .split_at(path)
            .map(|(axis, children)| least.lengths(children, axis, None))
            .unwrap_or_default()
    }

    /// Whether dropping `source` on pane `target` in the window `which`
    /// leaves every pane it draws room for its least size, so the drop is
    /// offered there.
    fn drop_fits(&self, which: impl Which, source: Dragged, target: u64, landing: Landing) -> bool {
        views::drop_fits(
            &self.view_of(which).root,
            source,
            target,
            landing,
            self.zoom_of(which).group,
            self.windows.get(which).layout.room,
        )
    }
}

pub(super) fn focus(s: &mut App, pane: u64, tx: &mut Tx) {
    s.pane_focus(tx.window_key(), pane, true);
    crate::ui::focus(tx, pane_key(pane));
}

fn wake(tx: &mut Tx) {
    tx.instant();
    // Visibility is read by poll, which ran before the key or press.
    tx.wake_after(Duration::ZERO);
}

/// Keeps the layout the window's gap drag began from as its undo step,
/// saves the pages and draws the window again.
pub(crate) fn record(s: &mut App, drag: PageDrag<crate::state::GapDrag>, tx: &mut Tx) {
    let key = tx.window_key().map(str::to_owned);
    let key = key.as_deref();
    if let Some(page) = s.pages.get(&drag.page) {
        s.windows
            .get_mut(key)
            .pages
            .layouts
            .entry(drag.page.clone())
            .or_default()
            .record(drag.drag.before, page);
    }
    crate::pages::save(s);
    wake(tx);
}

/// Changes the page the acting window shows, then moves that window's
/// keyboard off a pane the change took away, keeps the window's records
/// of where the remaining panes were drawn, and saves the pages. Every
/// window's own data for the page is made right by [`App::edit_page`].
fn edit<T>(
    s: &mut App,
    change: impl FnOnce(&mut alfonso_core::views::Page) -> Option<T>,
    tx: &mut Tx,
) -> Option<T> {
    let key = tx.window_key().map(str::to_owned);
    let key = key.as_deref();
    if !s.view_of(key).is_page() {
        return None;
    }
    let id = s.view_of(key).id.clone();
    let done = s.edit_page(key, &id, true, change)?;
    adopt(s, tx);
    crate::pages::save(s);
    wake(tx);
    Some(done)
}

/// After the page the acting window shows changed: a pane that left it
/// gives up the keyboard. Rune reports a rect only when it changes: an
/// element that an edit left where it was is never reported again. So the
/// records of where panes were drawn are not emptied here. Emptied, a split
/// whose box the edit did not move had no record until the window was
/// resized, and its gaps took no drag at all; the same held for the places
/// panes are dropped on. A record of an element the edit did move is
/// corrected by Rune's next report.
fn adopt(s: &mut App, tx: &mut Tx) {
    let key = tx.window_key().map(str::to_owned);
    let key = key.as_deref();
    let root = &s.page_of(key).root;
    let gone = s
        .windows
        .get(key)
        .focused_pane
        .is_some_and(|pane| root.find(pane).is_none());
    let kept: Vec<u64> = s
        .windows
        .get(key)
        .layout
        .pane_rects
        .keys()
        .copied()
        .filter(|pane| root.find(*pane).is_some())
        .collect();
    let window = s.windows.get_mut(key);
    if gone {
        *window.focused_pane = None;
        tx.blur();
    }
    window
        .layout
        .pane_rects
        .retain(|pane, _| kept.contains(pane));
    *window.gap_hover = None;
}

/// A reshape that clones the tree, edits it, and keeps the result as a
/// layout the person made, moving the keyboard to the pane it returns.
fn reshape(s: &mut App, change: impl FnOnce(&mut Node) -> Option<u64>, tx: &mut Tx) {
    let pane = edit(
        s,
        |page| {
            let mut root = page.root.clone();
            let pane = change(&mut root)?;
            page.install_root(root, true);
            Some(pane)
        },
        tx,
    );
    if let Some(pane) = pane {
        focus(s, pane, tx);
    }
}

/// Puts the page the acting window shows back to its template, filling
/// its groups with the Alfonsos that window shows, then the rail's.
pub(crate) fn reset(s: &mut App, tx: &mut Tx) {
    let key = tx.window_key().map(str::to_owned);
    let key = key.as_deref();
    if !s.view_of(key).is_page() {
        return;
    }
    let id = s.view_of(key).id.clone();
    let candidates = s.group_candidates();
    let acting = s.windows.number(key);
    let model = crate::shown::ShownBy::peek(&s.model);
    if !s.pages.reset(
        &id,
        acting,
        |agent| crate::state::pick_shows(model, agent),
        &candidates,
        s.windows.pages_mut(),
    ) {
        return;
    }
    s.settle_windows(key);
    adopt(s, tx);
    crate::pages::save(s);
    wake(tx);
}

fn undo(s: &mut App, redo: bool, tx: &mut Tx) {
    let key = tx.window_key().map(str::to_owned);
    let key = key.as_deref();
    let id = s.view_of(key).id.clone();
    if !s
        .windows
        .get(key)
        .pages
        .layouts
        .get(&id)
        .is_some_and(|history| history.can_take(redo))
    {
        return;
    }
    let acting = s.windows.number(key);
    let model = crate::shown::ShownBy::peek(&s.model);
    let window = &mut *s.windows.get_mut(key).pages;
    let Some(history) = window.layouts.get_mut(&id) else {
        return;
    };
    let Some(page) = s.pages.get_mut(&id) else {
        return;
    };
    let before = page.root.clone();
    let choices = window.choices.for_page(&id);
    if !history.take(redo, page, choices, |agent| {
        crate::state::pick_shows(model, agent)
    }) {
        return;
    }
    views::reconcile_page_edit(page, &before, acting, s.windows.pages_mut());
    s.settle_windows(key);
    adopt(s, tx);
    crate::pages::save(s);
    wake(tx);
}

fn resize(s: &mut App, pane: u64, direction: Direction, tx: &mut Tx) {
    let key = tx.window_key().map(str::to_owned);
    let key = key.as_deref();
    let Some((path, index)) = views::resize_target(&s.view_of(key).root, pane, direction) else {
        return;
    };
    let places = s.layout_places(key);
    let Some(sizes) = places.splits.get(&path) else {
        return;
    };
    let look = LayoutLook {
        held: &|path| places.splits.get(path).cloned(),
        shown: &|_, _| true,
    };
    let edges = views::resize_edges(&s.view_of(key).root, &path, &look);
    let Some((gap, next)) =
        views::resize_step(sizes, index, direction, views::RESIZE_STEP, edges.as_ref())
    else {
        return;
    };
    let by = if gap == index {
        next - sizes[index]
    } else {
        sizes[index] - next
    };
    let least = s.least_lengths(key, &path);
    edit(
        s,
        |page| {
            let mut root = page.root.clone();
            crate::views::drag_gap(root.split_mut(&path)?, sizes, &least, gap, by);
            (root != page.root).then(|| page.install_root(root, true))
        },
        tx,
    );
}

pub(crate) fn replace(s: &mut App, pane: u64, component: Component, tx: &mut Tx) {
    reshape(
        s,
        |root| {
            root.set_component(pane, component).then_some(())?;
            if component == Component::Chat && root.chat_detail(pane).is_none() {
                root.set_chat_detail(pane, Default::default());
            }
            Some(pane)
        },
        tx,
    );
}

pub(crate) fn add_group(s: &mut App, agent: &str, tx: &mut Tx) {
    let key = tx.window_key().map(str::to_owned);
    let key = key.as_deref();
    let Some(from) = s.focused_group_of(key) else {
        return;
    };
    let places = s.layout_places(key);
    let axis = views::longer_side(&s.view_of(key).root, from, &places);
    let Some(group) = edit(s, |page| page.add_group(from, agent, axis), tx) else {
        return;
    };
    let to = views::group_focus(&s.view_of(key).root, group);
    let page = s.view_of(key).id.clone();
    let zooms = &mut s.windows.get_mut(key).pages.zooms;
    zooms.entry(page).or_default().group = None;
    if let Some(pane) = to {
        focus(s, pane, tx);
    }
}

pub(crate) fn remove_group(s: &mut App, group: u64, tx: &mut Tx) {
    let key = tx.window_key().map(str::to_owned);
    let key = key.as_deref();
    let last = s
        .windows
        .get(key)
        .pages
        .last_group
        .get(&s.view_of(key).id)
        .copied();
    reshape(
        s,
        |root| {
            views::remove_group(root, group).then_some(())?;
            views::group_focus(root, views::group_after_removal(root, group, last)?)
        },
        tx,
    );
}

/// What the rail's group row for `agent` does from the window `key`: on the
/// page it shows when that has a group, else on the first tab page with
/// one, it removes the first group showing `agent` in this window, or adds
/// a group for `agent`. None when no tab page has a group.
pub(crate) fn rail_group(s: &App, key: impl Which, agent: &str) -> Option<RailGroup> {
    let window = &s.windows.get(key).pages;
    resolve_rail_group(&s.pages, &window.shown, &window.choices, agent, |shown| {
        crate::state::pick_shows(&s.model, shown)
    })
}

/// Toggles `agent`'s group as the rail's group row does, resolved now.
pub(crate) fn toggle_rail_group(s: &mut App, agent: &str, tx: &mut Tx) {
    if let Some(group) = rail_group(s, tx.window_key(), agent) {
        act_on_rail_group(s, agent, &group, tx);
    }
}

/// Carries out a group row bound when its menu opened. The row is checked
/// again and never switched: a page or group gone since, or a group left as
/// its page's only one, takes nothing. The window then shows the page.
pub(crate) fn act_on_rail_group(s: &mut App, agent: &str, group: &RailGroup, tx: &mut Tx) {
    let Some(page) = group.target(&s.pages) else {
        return;
    };
    let full = page.root.groups().len() >= views::MAX_GROUPS;
    if s.view_of(tx.window_key()).id != group.page {
        s.open_view(&group.page, tx);
    }
    match group.action {
        RailGroupAction::Remove(id) => remove_group(s, id, tx),
        RailGroupAction::Add if full => crate::pages::notify(
            s,
            format!(
                "A view shows up to {} Fonsos. Remove one to add another.",
                views::MAX_GROUPS
            ),
            tx,
        ),
        RailGroupAction::Add => add_group(s, agent, tx),
    }
}

pub(crate) fn pane_action(
    s: &mut App,
    pane: u64,
    action: alfonso_core::menus::PaneAction,
    tx: &mut Tx,
) {
    use alfonso_core::menus::PaneAction::*;
    match action {
        SplitRight | SplitDown => {
            let axis = if action == SplitRight {
                Axis::Row
            } else {
                Axis::Column
            };
            if let Some(new) = edit(s, |page| page.split_pane(pane, axis), tx) {
                focus(s, new, tx);
            }
        }
        Replace => crate::panes::commands::open_components(s, tx.window_key(), pane),
        Close => {
            if let Some(group) = views::group_emptied_by(&s.page_of(tx.window_key()).root, pane) {
                remove_group(s, group, tx);
            } else {
                reshape(s, |root| views::close_pane(root, pane), tx);
            }
        }
        Zoom => zoom_pane(s, Some(pane), tx),
        TakeOutTab => {
            // The tab taken out is the one this window shows in the pane.
            let shown = s
                .view_of(tx.window_key())
                .root
                .pane_tabs(pane)
                .map(|(shown, _)| shown);
            if let Some(tab) = shown
                && let Some(new) = edit(s, |page| page.take_out_tab(pane, tab), tx)
            {
                focus(s, new, tx);
            }
        }
        Copy => unreachable!("copy is not a layout action"),
    }
}

fn zoom_pane(s: &mut App, pane: Option<u64>, tx: &mut Tx) {
    let key = tx.window_key().map(str::to_owned);
    let key = key.as_deref();
    let mut zoom = s.zoom_of(key);
    zoom.toggle_pane(pane, !s.view_of(key).is_page());
    let view = s.view_of(key).id.clone();
    s.windows.get_mut(key).pages.zooms.insert(view, zoom);
    if let Some(pane) = pane {
        focus(s, pane, tx);
    }
    wake(tx);
}

pub(crate) fn show_all_groups(s: &mut App, tx: &mut Tx) {
    let key = tx.window_key().map(str::to_owned);
    let key = key.as_deref();
    let page = s.view_of(key).id.clone();
    s.windows
        .get_mut(key)
        .pages
        .zooms
        .entry(page)
        .or_default()
        .group = None;
    if let Some(pane) = s.windows.get(key).focused_pane.or_else(|| {
        s.focused_group_of(key)
            .and_then(|group| views::group_focus(&s.view_of(key).root, group))
    }) {
        focus(s, pane, tx);
    }
    wake(tx);
}

pub(crate) fn group_zoom(s: &mut App, group: Option<u64>, tx: &mut Tx) {
    let key = tx.window_key().map(str::to_owned);
    let key = key.as_deref();
    let mut zoom = s.zoom_of(key);
    zoom.toggle_group(&s.view_of(key).root, group);
    let view = s.view_of(key).id.clone();
    s.windows.get_mut(key).pages.zooms.insert(view, zoom);
    let root = &s.view_of(key).root;
    let focused = s.windows.get(key).focused_pane.filter(|&pane| {
        zoom.group
            .is_none_or(|group| root.group_of(pane) == Some(group))
    });
    if let Some(pane) =
        focused.or_else(|| zoom.group.and_then(|group| views::group_focus(root, group)))
    {
        focus(s, pane, tx);
    }
    wake(tx);
}

fn direction(key: &Key) -> Option<Direction> {
    Some(match key {
        Key::Left => Direction::Left,
        Key::Right => Direction::Right,
        Key::Up => Direction::Up,
        Key::Down => Direction::Down,
        _ => return None,
    })
}

pub(crate) fn key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    use alfonso_core::menus::PaneAction;
    let window = tx.window_key().map(str::to_owned);
    let window = window.as_deref();
    // Under a quick session layout mode waits as it is: its keys, and the
    // page's undo, would change a page the person can't see.
    if s.covered(window) {
        return navigate(s, ev, tx);
    }
    if s.windows.get(window).dialog.is_some() || *s.windows.get(window).pane_letters {
        return false;
    }
    let mods = ev.mods;
    if mods.alt {
        return false;
    }
    if matches!(ev.key, Key::Command('z' | 'Z')) {
        // This runs as the window body's key preview, which hears a key
        // before the focused control does. A text field that takes typing
        // has its own undo and redo on these keys, so while one has the
        // keyboard the key is left to it, also when it has nothing left to
        // undo: the page's layout only changes when no such field has focus.
        // A read-only text (a reader, selectable prose) takes no undo, so
        // the page's undo still works there.
        if tx.text_focused() {
            return false;
        }
        undo(s, mods.shift, tx);
        return true;
    }
    if mods.cmd || mods.ctrl || mods.logo {
        return false;
    }
    let focused = *s.windows.get(window).focused_pane;
    let text = match &ev.key {
        Key::Text(text) => text.as_str(),
        _ => "",
    };
    if !s.windows.get(window).layout.on {
        if ev.key == Key::Escape && s.zoom_of(window).group.is_some() {
            show_all_groups(s, tx);
            return true;
        }
        return false;
    }
    // Return finishes while a pane has the keyboard. On a button, Return and
    // Space press that button.
    if (ev.key == Key::Enter || text == " ")
        && tx
            .focused()
            .is_some_and(|key| focused.is_none_or(|pane| key != pane_key(pane)))
    {
        return false;
    }
    let joining = std::mem::take(&mut s.windows.get_mut(window).layout.join);
    if !mods.shift && (text == "w" || matches!(ev.key, Key::Escape | Key::Enter)) {
        s.windows.get_mut(window).layout.on = false;
        if s.windows.get(window).pages.pane_drag.is_some() {
            s.windows.get_mut(window).pages.pane_drag = None;
        }
        tx.instant();
        return true;
    }
    if let Some(direction) = direction(&ev.key) {
        if mods.shift {
            if let Some(pane) = focused {
                resize(s, pane, direction, tx);
            }
        } else {
            let places = s.layout_places(window);
            if joining {
                if let Some(from) = focused
                    && let Some(into) = views::nearest_pane(&places.panes, from, direction)
                {
                    reshape(
                        s,
                        |root| {
                            let emptied = views::group_emptied_by(root, from);
                            root.join(from, into).then_some(())?;
                            if let Some(group) = emptied {
                                views::remove_group(root, group);
                            }
                            Some(into)
                        },
                        tx,
                    );
                }
            } else if let Some(to) =
                views::focus_toward(&s.view_of(window).root, &places, focused, direction)
            {
                focus(s, to, tx);
            }
        }
        return true;
    }
    if ev.key == Key::Tab {
        let panes = s.view_of(window).root.panes();
        let at = focused.and_then(|id| panes.iter().position(|(pane, _)| *pane == id));
        if let Some(next) = window_keys::step(panes.len(), at, if mods.shift { -1 } else { 1 }) {
            focus(s, panes[next].0, tx);
        }
        return true;
    }
    let action = match (text, mods.shift) {
        ("v", false) => Some(PaneAction::SplitRight),
        ("s", false) => Some(PaneAction::SplitDown),
        ("r", false) => Some(PaneAction::Replace),
        ("x", false) => Some(PaneAction::Close),
        ("z", false) => Some(PaneAction::Zoom),
        ("u", false) => Some(PaneAction::TakeOutTab),
        _ => None,
    };
    if let Some(action) = action {
        if let Some(pane) = focused {
            pane_action(s, pane, action, tx);
        } else if action == PaneAction::Zoom {
            zoom_pane(s, None, tx);
        }
        return true;
    }
    match (text, mods.shift) {
        ("t", false) => s.windows.get_mut(window).layout.join = true,
        ("a", false) => crate::panes::commands::open_groups(s, tx),
        ("x" | "X", true) => {
            if let Some(group) = s.focused_group_of(window) {
                remove_group(s, group, tx);
            }
        }
        ("z" | "Z", true) => group_zoom(s, s.focused_group_of(window), tx),
        _ => {}
    }
    // In this mode the window owns the pane's single-letter keys, not its contents.
    true
}

/// While the panes show letters, the next key picks the pane with its letter
/// or only puts the letters away, and goes no further.
pub(crate) fn pick_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !*s.windows.get(tx.window_key()).pane_letters {
        return false;
    }
    let panes = s.view_of(tx.window_key()).root.panes();
    if let Key::Text(key) = &ev.key
        && let Some(at) = window_keys::pick_pane(panes.len(), key)
    {
        crate::ui::focus(tx, pane_key(panes[at].0));
    }
    *s.windows.get_mut(tx.window_key()).pane_letters = false;
    true
}

/// Outside layout mode, only keys left over by the focused pane can rearrange it.
pub(crate) fn fallback_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let window = tx.window_key().map(str::to_owned);
    let window = window.as_deref();
    if s.covered(window) {
        return session_key(s, ev, tx);
    }
    if s.windows.get(window).layout.on || ev.mods != Mods::default() {
        return false;
    }
    let Some(pane) = s
        .windows
        .get(window)
        .focused_pane
        .filter(|&pane| tx.focused() == Some(pane_key(pane).as_str()))
    else {
        return false;
    };
    let Key::Text(text) = &ev.key else {
        return false;
    };
    match text.as_str() {
        "t" => {
            let changed = s.next_pane_tab(window, pane);
            if changed {
                s.pointer_leads(window, false);
            }
            return changed;
        }
        "w" if s.view_of(window).is_page() => {
            s.windows.get_mut(window).layout.on = true;
            tx.instant();
        }
        "r" if s.view_of(window).is_page() => {
            pane_action(s, pane, alfonso_core::menus::PaneAction::Replace, tx)
        }
        _ => return false,
    }
    true
}

/// A key left over by a quick session's pane that has the keyboard itself:
/// `t` shows its next tab, for this visit alone, and from `w` on keys move
/// between the session's panes. The other keys would change the page under
/// the session, which the person can't see.
fn session_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let window = s.windows.id_of(tx.window_key());
    let Some(at) = area::visit(s, window)
        .filter(|visit| visit.rooted().is_some_and(|pane| on_pane(pane, tx)))
        .map(|visit| visit.at())
    else {
        return false;
    };
    match &ev.key {
        Key::Text(text) if ev.mods == Mods::default() => match text.as_str() {
            "t" => {
                let changed = area::next_tab(s, window);
                if changed {
                    s.pointer_leads(window, false);
                }
                changed
            }
            "w" => {
                // Not while a held `w` that just ended the mode repeats.
                if !tx.key_repeat() {
                    s.windows.get_mut(window).layout.session = Some(at);
                    tx.instant();
                }
                true
            }
            _ => false,
        },
        _ => false,
    }
}

/// Whether pane `pane` itself has the keyboard, not a control inside it.
fn on_pane(pane: u64, tx: &Tx) -> bool {
    tx.focused() == Some(pane_key(pane).as_str())
}

/// A key while keys move between the panes of the quick session in the
/// window `tx` runs in, before the pane that has the keyboard hears it. Every
/// key without a shortcut's modifier is taken, so none acts on that pane.
fn navigate(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let window = s.windows.id_of(tx.window_key());
    let Some(pane) = s.navigated_pane(window).filter(|&pane| on_pane(pane, tx)) else {
        return false;
    };
    let mods = ev.mods;
    if matches!(ev.key, Key::Command(_)) || mods.alt || mods.cmd || mods.ctrl || mods.logo {
        return false;
    }
    match (&ev.key, direction(&ev.key)) {
        (_, Some(direction)) if mods.shift => move_edge(s, window, pane, direction),
        (_, Some(direction)) => {
            let places = s.layout_places(window);
            let to = area::visit(s, window).and_then(|visit| {
                views::focus_toward(visit.tree(), &places, Some(pane), direction)
            });
            if let Some(to) = to {
                crate::ui::focus(tx, pane_key(to));
            }
        }
        (Key::Tab, _) => {
            let panes = area::visit(s, window).map_or_else(Vec::new, |visit| visit.tree().panes());
            let at = panes.iter().position(|(id, _)| *id == pane);
            let by = if mods.shift { -1 } else { 1 };
            if let Some(next) = window_keys::step(panes.len(), at, by) {
                crate::ui::focus(tx, pane_key(panes[next].0));
            }
        }
        // A held key ends the mode or zooms once, however often it repeats.
        (key, _) if !mods.shift && !tx.key_repeat() => match key {
            Key::Escape | Key::Enter => leave_session_panes(s, window),
            Key::Text(text) if text == "w" => leave_session_panes(s, window),
            Key::Text(text) if text == "z" => {
                let at = area::visit(s, window).map(|visit| visit.at());
                if at.is_some_and(|at| area::toggle_zoom(s, window, at, pane)) {
                    crate::ui::focus(tx, pane_key(pane));
                }
            }
            _ => {}
        },
        _ => {}
    }
    tx.instant();
    true
}

/// Moves the divider on the side of pane `pane` that `direction` points to
/// one step that way, in the panes of the quick session in the window
/// `window`. Nothing moves where that divider is at its stop, nor while the
/// pointer holds one.
fn move_edge(s: &mut App, window: WindowId, pane: u64, direction: Direction) {
    let Some(visit) = area::visit(s, window).filter(|visit| visit.held_gap().is_none()) else {
        return;
    };
    let (at, root) = (visit.at(), visit.tree());
    let Some((path, gap)) = views::edge_toward(root, pane, direction) else {
        return;
    };
    let places = s.layout_places(window);
    let Some(sizes) = places.splits.get(&path) else {
        return;
    };
    let look = LayoutLook {
        held: &|path| places.splits.get(path).cloned(),
        shown: &|_, _| true,
    };
    let edges = views::resize_edges(root, &path, &look);
    let least = s.least_lengths(window, &path);
    let Some(by) = views::edge_step(sizes, &least, gap, direction, edges.as_ref()) else {
        return;
    };
    let sizes = sizes.clone();
    area::change(s, window, |visit| {
        if !visit.hold_gap(at, &path, gap, sizes, least) {
            return false;
        }
        let moved = visit.drag_gap(&path, gap, by);
        visit.drop_gap(&path, gap, false);
        moved
    });
}

/// Keys act again on the pane of the quick session in the window `which`
/// that has the keyboard, not on where it goes. The session's sizes and its
/// zoom stay.
pub(crate) fn leave_session_panes(s: &mut App, which: impl Which) {
    if s.windows.get(which).layout.session.is_some() {
        s.windows.get_mut(which).layout.session = None;
    }
}

/// A pane of the quick session in the window `which` lost the keyboard
/// itself. Keys go on moving between the session's panes only if another of
/// them has it now.
pub(crate) fn left_session_pane(s: &mut App, which: impl Which, tx: &Tx) {
    let on_another = area::visit(s, which).is_some_and(|visit| {
        visit
            .tree()
            .panes()
            .iter()
            .any(|(pane, _)| on_pane(*pane, tx))
    });
    if !on_another {
        leave_session_panes(s, which);
    }
}

/// Finds the pane under the pointer on release, not the pane last
/// highlighted, in the window `which`.
pub(crate) fn landing_at(s: &App, which: impl Which, [x, y]: [f32; 2]) -> Option<(u64, Landing)> {
    s.shown_panes(which).into_iter().find_map(|(id, _)| {
        let &[left, top, width, height] = s.windows.get(which).layout.pane_rects.get(&id)?;
        let x = x - left;
        let y = y - top;
        (x >= 0. && x < width && y >= 0. && y < height)
            .then(|| (id, views::landing(x, y, width, height)))
    })
}

/// A pane or tab dragged by its header. The drag is the window's own, on
/// the page it began on; a change to that page's shape from another window
/// ends it, and its release then moves nothing.
pub(crate) fn drag(s: &mut App, source: Dragged, event: &Drag, tx: &mut Tx) {
    let window = tx.window_key().map(str::to_owned);
    let window = window.as_deref();
    let point = event.window_point();
    // A drop onto the dragged pane itself moves nothing, unless a tab comes
    // out beside it; nor is one offered that would leave a pane below its
    // least size in the window as it is.
    let target = landing_at(s, window, point).filter(|&(pane, landing)| {
        (pane != source.pane || (source.tab.is_some() && matches!(landing, Landing::Beside(_))))
            && s.drop_fits(window, source, pane, landing)
    });
    let page = s.windows.get(window).pages.shown.clone();
    // What the drop puts in its place: the tab dragged, or what the dragged
    // pane shows in this window.
    let dropped = source.tab.or_else(|| {
        s.view_of(window)
            .root
            .pane_tabs(source.pane)
            .map(|(shown, _)| shown)
    });
    match event.phase {
        Phase::Down => {
            s.windows.get_mut(window).pages.pane_drag = Some(PageDrag {
                page,
                drag: PaneDrag {
                    source,
                    point,
                    target: None,
                    moved: false,
                },
            });
        }
        Phase::Move => {
            if let Some(drag) = &mut s.windows.get_mut(window).pages.pane_drag {
                drag.drag.point = point;
                drag.drag.target = target;
                drag.drag.moved |= event.dx.abs().max(event.dy.abs()) >= 3.;
            }
        }
        Phase::Up => {
            let live = s.windows.get(window).pages.pane_drag.is_some();
            if live
                && s.windows
                    .get_mut(window)
                    .pages
                    .pane_drag
                    .take()
                    .is_some_and(|drag| drag.page == page && drag.drag.moved)
                && !event.cancelled()
                && let Some((target, landing)) = target
                && let Some(pane) = edit(
                    s,
                    |page| {
                        let emptied = views::group_emptied_by_drop(&page.root, source, target);
                        let pane = page.drop_pane(source, target, landing)?;
                        if let Some(group) = emptied {
                            page.edit_root(|root| views::remove_group(root, group));
                        }
                        Some(pane)
                    },
                    tx,
                )
            {
                // The pane a drop lands in keeps what it showed in every
                // other window; this one shows what it dropped there.
                if let Some(dropped) = dropped {
                    s.show_tab(window, pane, dropped);
                }
                focus(s, pane, tx);
            }
        }
    }
    tx.instant();
}

/// Starts a picture with the same tree the live actions would leave.
pub(crate) fn scene(s: &mut App, name: &str) {
    s.show_page(if matches!(name, "group" | "long") {
        "Transcripts"
    } else {
        "Focus"
    });
    s.windows.scene_mut().layout.on = true;
    let pane_of = |s: &App, component| {
        s.windows
            .scene()
            .view
            .root
            .panes()
            .into_iter()
            .find(|(_, c)| *c == component)
            .map(|(pane, _)| pane)
    };
    let first = s.windows.scene().view.root.panes()[0].0;
    let mut focused = pane_of(s, Component::Alfonso).unwrap_or(first);
    match name {
        "split" | "split-after" => {
            if let Some(pane) = s.edit_shown(|page| page.split_pane(focused, Axis::Row)) {
                focused = pane;
                if name == "split" {
                    crate::panes::commands::open_components(s, crate::state::SCENE, pane);
                } else {
                    s.edit_shown(|page| {
                        page.edit_root(|root| root.set_component(pane, Component::Timeline))
                    });
                }
            }
        }
        "tabs" => {
            if let (Some(from), Some(into)) =
                (pane_of(s, Component::Board), pane_of(s, Component::Chat))
                && s.edit_shown(|page| page.edit_root(|root| root.join(from, into)))
            {
                focused = into;
            }
        }
        "zoom" => {
            focused = pane_of(s, Component::Chat).unwrap_or(focused);
            let view = s.windows.scene().view.id.clone();
            s.windows.scene_mut().pages.zooms.insert(
                view,
                Zoom {
                    pane: Some(focused),
                    group: None,
                },
            );
        }
        "group" => {
            let shown = s.windows.scene().view.root.groups();
            let outside = s
                .model
                .by_need()
                .into_iter()
                .find(|a| !shown.iter().any(|(_, id)| *id == a.id))
                .map(|a| a.id.clone());
            if let Some(agent) = outside
                && let Some((from, _)) = shown.first()
                && let Some(group) = s.edit_shown(|page| page.add_group(*from, &agent, Axis::Row))
            {
                focused =
                    views::group_focus(&s.windows.scene().view.root, group).unwrap_or(focused);
            }
        }
        "drag" => {
            let source = Dragged {
                pane: focused,
                tab: None,
                title: Component::Alfonso.title(),
            };
            if let Some(target) = pane_of(s, Component::Chat) {
                s.windows.scene_mut().layout.scene_target = Some((source, target));
            }
        }
        "long" => {
            s.edit_shown(|page| {
                page.set_title(
                    "Observatory rollout coordination across asynchronous release environments"
                        .into(),
                )
            });
            for agent in &mut s.model.agents {
                agent.name =
                    "Observatory Release Coordinator for International Deployment and Operations"
                        .into();
                agent.status =
                    "Reviewing deployment readiness across the international operations workspaces"
                        .into();
            }
        }
        _ => {}
    }
    *s.windows.scene_mut().focused_pane = Some(focused);
    if s.windows.scene().dialog.is_none() {
        *s.windows.scene_mut().status_scene_focus = Some(focused);
    }
}
