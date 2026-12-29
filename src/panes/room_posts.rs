//! The picked room: its history, and the message box the person posts from.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::rc::{Rc, Weak};

use alfonso_core::panes::room::dialog::Open;
use alfonso_core::panes::room::{self as rules, links, posting};
use alfonso_core::panes::rooms;
use alfonso_core::wire::rooms::{Room, RoomFeed};
use rune::{El, GrowthSpec, Key, KeyEvent, Mods, ScrollFade, ScrollSpec, Tx, col, el};

use super::{Drawn, notice, room};
use crate::state::{App, InWindow, SCENE, Which, WindowId};
use crate::ui::action::Painted;
use crate::views::Component;

pub(crate) mod actions;
mod draw;
mod send;
pub(crate) mod shared;
pub(crate) mod waiting;

#[cfg(test)]
pub(crate) use send::Calls;
pub(crate) use send::{box_key, words_key};

/// Selects a link on the last sample post without sending or opening it.
pub(crate) fn link_scene(s: &mut App, pane: u64) {
    use alfonso_core::wire::rooms::Happening;
    let id = s.picked_room_id(SCENE).expect("the sample room").to_owned();
    let (feed, _) = s.data.sample_room_feed(&id);
    let room = feed.room.as_deref().expect("the sample room");
    let event = feed
        .read
        .as_mut()
        .unwrap()
        .as_mut()
        .unwrap()
        .events
        .last_mut()
        .unwrap();
    let Happening::Post { text, .. } = &mut event.what else {
        panic!("the last sample event is a post")
    };
    *text =
        "The [earlier note](#1) describes the checks. Please include them in the review.".into();
    let mut view = View::new(room, false, false);
    view.reached = links::stops([(format!("post-{}", event.seq), text.as_str())])
        .into_iter()
        .next()
        .map(|stop| (stop, 0.));
    let views = &mut s.windows.scene_mut().panes.room_posts.views;
    views.get_mut().insert(pane, view);
    *s.data.room_rows_version += 1;
}

/// Gives the last sample post minted ids to open, for a picture of linked ids.
/// Nothing is sent.
pub(crate) fn id_links_scene(s: &mut App) {
    use alfonso_core::wire::rooms::Happening;
    let id = s.picked_room_id(SCENE).expect("the sample room").to_owned();
    let (feed, _) = s.data.sample_room_feed(&id);
    let event = feed
        .read
        .as_mut()
        .unwrap()
        .as_mut()
        .unwrap()
        .events
        .last_mut()
        .unwrap();
    let Happening::Post { text, .. } = &mut event.what else {
        panic!("the last sample event is a post")
    };
    *text = "The map is in ask_1234abcd4e7a3b05 and `ask_0123456789abcdef`, \
        the file in art_0123456789abcdef and the count in wi_1234abcd."
        .into();
}

/// Stages a draft's words and passages for a screenshot scene without posting.
pub(crate) fn quote_scene(s: &mut App, room: &str, parts: &[(&str, &str)], after: &str) {
    send::scene(s, room, parts, after);
}

/// What a room's draft holds, as every window shows it.
#[cfg(test)]
pub(crate) fn mention_field<'a>(s: &'a App, room: &str) -> Option<&'a alfonso_core::drafts::Draft> {
    s.panes.room_posts.drafts.draft(room)
}

/// The last field of a room's message box as the window `which` edits it,
/// where the names list completes a mention.
pub(crate) fn mention_editor<'a>(
    s: &'a App,
    which: impl Which,
    room: &str,
) -> Option<&'a rune::TextEdit> {
    Some(&s.windows.find(which)?.boxes.room(room)?.draft.after)
}

pub(crate) use send::{keep_draft, publish as publish_draft, sync_boxes, voice_words};

/// The editable last field while its room remains the picked writable room.
pub(crate) fn mention_edit<'a>(
    s: &'a mut App,
    which: impl Which,
    pane: u64,
    room: &str,
) -> Option<&'a mut rune::TextEdit> {
    host_room(s, which, pane).filter(|picked| picked.can_post && picked.id == room)?;
    Some(&mut send::editor(s, which, room).after)
}

/// The names a mention in the picked room may put in its member group.
pub(crate) fn mentionable(s: &App, room: &str) -> Vec<(String, Option<String>)> {
    s.data
        .room_feed(room)
        .read
        .as_ref()
        .and_then(|read| read.as_ref().ok())
        .map(|read| posting::mentionable(read, &|id| s.agent(id).map(|agent| agent.name.clone())))
        .unwrap_or_default()
}

const ROW_GUESS: f32 = 72.;
const LAST_GAP: f32 = 16.;

/// The rooms' history on screen, shared by every window that shows a room, and
/// the drafts and repair questions, which are the person's own
/// whichever window they were made in. Each Room pane's scroll and folds are
/// the window's own ([`Views`]).
#[derive(Default)]
pub struct State {
    history: RefCell<HashMap<String, Rc<History>>>,
    /// The room composers' open editors for unposted drafts.
    drafts: send::Drafts,
    repair: alfonso_core::panes::room::shared::RepairQuestion,
}

/// The scroll, folds, selection and link of each Room pane in one window,
/// and what its panes asked of the next poll: an older page, or a seek to a
/// post. Kept in the window's `PaneViews`, so two windows on the same room
/// scroll and fold it apart, and each window's poll serves its own panes.
#[derive(Default)]
pub struct Views {
    views: RefCell<HashMap<u64, View>>,
    // A room change replaces its View, so the counter must outlive it.
    join_revision: Cell<u64>,
    paste: Option<Box<send::screenshot::Pending>>,
    #[cfg(test)]
    paste_cache: Option<std::path::PathBuf>,
    older: HashMap<u64, String>,
    seek: HashMap<u64, Seeking>,
}

struct History {
    room: String,
    revision: (u64, u64, bool),
    served: u64,
    events: usize,
    /// The person's posts on their way to the room, by request, which draw
    /// at its end as their own.
    sending: Vec<String>,
    keys: Vec<String>,
    rows: Vec<rules::Row>,
}

struct View {
    room: String,
    join: Weak<Painted<JoinOffer>>,
    height: f32,
    position: Rc<Cell<f32>>,
    scrolled_up: bool,
    unfolded: HashSet<String>,
    all: bool,
    mark: Option<(u64, f64)>,
    shown: u64,
    failure: Option<(String, f64)>,
    /// Whether the next post goes out urgent. It counts only while the
    /// draft addresses someone in a channel, and turns off after each post.
    urgent: bool,
    /// Changing Urgent, even back to its old value, cancels the device's
    /// pending confirmation of the room post.
    urgency_revision: u64,
    /// What the person selected in the posts, while it is still selected.
    selected: String,
    visible: Range<usize>,
    reached: Option<(links::Stop, f32)>,
    /// The stored post the pointer is on, which shows its bar of Agree and
    /// More, and which the Agree key agrees with.
    pointed: Option<u64>,
    /// The post whose bar the pointer is on. The bar floats over the posts,
    /// outside the post's own row, so the pointer leaving the row for it
    /// still points at that post.
    on_bar: Option<u64>,
    /// The post whose More button opened the window's menu. The menu hangs
    /// from that button, so the post keeps its bar while the menu is open.
    more: Option<u64>,
    /// An opening seek must land before its initial position counts as read.
    opening: bool,
    moved: Rc<Cell<bool>>,
    user_scroll: Rc<Cell<bool>>,
}

/// Only the view state that changes the drawn post rows. The composer and
/// the scroll bookkeeping do not belong to the row region's inputs.
#[derive(Clone)]
struct RowsLook {
    room: String,
    unfolded: HashSet<String>,
    all: bool,
    marked: Option<u64>,
    reached: Option<links::Stop>,
    ring: Option<u64>,
    woke: Option<(u64, String)>,
    /// Whether the posts offer Agree: the person may post in the room now
    /// and it runs ([`posting::offers_agree`]).
    agree: bool,
    /// The posts the person's agreements on their way name, which draw as
    /// agreed before the room's read shows them.
    agreeing: Vec<u64>,
    /// The window the rows are drawn in, whose view of the pane a press on
    /// a row changes. Part of no row's look, so left out of the hash.
    window: WindowId,
}

impl RowsLook {
    fn new(view: &View, window: WindowId) -> Self {
        Self {
            room: view.room.clone(),
            unfolded: view.unfolded.clone(),
            all: view.all,
            marked: view.mark.map(|(seq, _)| seq),
            reached: view.reached.as_ref().map(|(stop, _)| stop.clone()),
            ring: None,
            woke: None,
            agree: false,
            agreeing: Vec::new(),
            window,
        }
    }
}

impl Hash for RowsLook {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.room.hash(state);
        self.all.hash(state);
        self.marked.hash(state);
        self.ring.hash(state);
        self.woke.hash(state);
        self.agree.hash(state);
        self.agreeing.hash(state);
        self.reached
            .as_ref()
            .map(|stop| (&stop.post, &stop.destination))
            .hash(state);
        let mut unfolded: Vec<_> = self.unfolded.iter().collect();
        unfolded.sort_unstable();
        unfolded.hash(state);
    }
}

struct Seeking {
    room: String,
    seq: Option<u64>,
    reads: u32,
}

impl State {
    fn history(&self, s: &App, id: &str, feed: &RoomFeed) -> Option<Rc<History>> {
        let read = feed.read.as_ref()?.as_ref().ok()?;
        let revision = (
            *s.data.room_rows_version,
            feed.watch_revision(),
            feed.hub_state().is_some(),
        );
        let pending = s.data.room_writes.pending(id);
        let sending: Vec<String> = pending
            .iter()
            .filter(|pending| {
                pending.room == id && pending.op == alfonso_core::wire::Op::CoreRoomPost
            })
            .map(|pending| pending.id.clone())
            .collect();
        let mut cache = self.history.borrow_mut();
        if let Some(history) = cache.get(id).filter(|history| {
            history.room == id
                && history.revision == revision
                && history.served == read.served
                && history.events == read.events.len()
                && history.sending == sending
        }) {
            return Some(history.clone());
        }
        let fleet = |id: &str| s.agent(id).map(|agent| agent.name.clone());
        let mut rows = rules::rows_of(read, s.fleet_model().now, &fleet, s.zone());
        rules::shared::with_room_sending(
            &mut rows,
            feed,
            pending,
            id,
            &s.data.room_dismissals,
            s.fleet_model().now,
            s.zone(),
        );
        let (keys, rows) = rows.into_iter().unzip();
        let history = Rc::new(History {
            room: id.into(),
            revision,
            served: read.served,
            events: read.events.len(),
            sending,
            keys,
            rows,
        });
        cache.insert(id.to_owned(), history.clone());
        Some(history)
    }

    pub(crate) fn keep_history(&self, held: &[&str]) {
        self.history
            .borrow_mut()
            .retain(|room, _| held.contains(&room.as_str()));
    }
}

/// A room as offered to the person. Unread counts and newer posts do
/// not change what Join means, but a new room with the same title does.
#[derive(Clone, PartialEq, Eq)]
struct JoinOffer {
    id: String,
    title: String,
    mode: String,
    state: String,
    can_post: bool,
}

impl JoinOffer {
    fn of(room: &Room) -> Self {
        Self {
            id: room.id.clone(),
            title: room.title.clone(),
            mode: room.mode.clone(),
            state: room.state.clone(),
            can_post: room.can_post,
        }
    }

    fn matches(&self, room: &Room) -> bool {
        self.id == room.id
            && self.title == room.title
            && self.mode == room.mode
            && self.state == room.state
            && self.can_post == room.can_post
    }
}

impl Views {
    fn drawn_join(&self, pane: u64, room: &Room) -> Rc<Painted<JoinOffer>> {
        let mut views = self.views.borrow_mut();
        let view = views.get_mut(&pane).expect("room body precedes its footer");
        let mut revision = self.join_revision.get();
        let drawn = Painted::bind(
            &mut view.join,
            &mut revision,
            JoinOffer::of(room),
            rules::JOIN,
        );
        self.join_revision.set(revision);
        drawn
    }

    fn older(&mut self, pane: u64, id: &str) {
        self.older.insert(pane, id.into());
    }

    pub(crate) fn drop_link(&mut self, pane: u64) -> bool {
        let Some(view) = self.views.get_mut().get_mut(&pane) else {
            return false;
        };
        if view.reached.take().is_some() {
            view.shown += 1;
            true
        } else {
            false
        }
    }
}

impl View {
    /// The post the pointer points at, on its row or on its bar.
    fn pointed(&self) -> Option<u64> {
        self.on_bar.or(self.pointed)
    }

    fn new(room: &str, all: bool, urgent: bool) -> Self {
        Self {
            room: room.into(),
            join: Weak::new(),
            height: 0.,
            position: Rc::new(Cell::new(0.)),
            scrolled_up: false,
            unfolded: HashSet::new(),
            all,
            mark: None,
            shown: 0,
            failure: None,
            urgent,
            urgency_revision: 0,
            selected: String::new(),
            visible: 0..0,
            reached: None,
            pointed: None,
            on_bar: None,
            more: None,
            opening: false,
            moved: Rc::new(Cell::new(false)),
            user_scroll: Rc::new(Cell::new(false)),
        }
    }
}

fn viewport(pane: u64, id: &str) -> String {
    format!("room-history-{pane}-{id}")
}

/// Notes that the pointer came onto post `seq` in pane `pane` of `window`
/// (`inside`), or left it: its row, or its bar (`bar`). Moving straight from
/// one to the other may report the arrival before the departure, so
/// leaving forgets only the post it names. Writes only a change, which
/// builds the pane again to move the bar, but not its posts.
fn point_at(s: &mut App, window: WindowId, pane: u64, seq: u64, inside: bool, bar: bool) {
    let slot = |view: &View| if bar { view.on_bar } else { view.pointed };
    let Some(held) = s
        .windows
        .find(window)
        .and_then(|own| own.panes.room_posts.views.borrow().get(&pane).map(slot))
    else {
        return;
    };
    let next = if inside {
        Some(seq)
    } else if held == Some(seq) {
        None
    } else {
        return;
    };
    if next == held {
        return;
    }
    if let Some(view) = s
        .windows
        .live_mut(window)
        .and_then(|own| own.panes.room_posts.views.get_mut().get_mut(&pane))
    {
        *if bar {
            &mut view.on_bar
        } else {
            &mut view.pointed
        } = next;
    }
}

fn post_list(pane: u64, id: &str) -> String {
    format!("room-posts-{pane}-{id}")
}

pub(crate) fn host_room(s: &App, which: impl Which, pane: u64) -> Option<&Room> {
    if pane == crate::dialog::room::PANE {
        let open = crate::dialog::room::opened(s, which)?;
        s.data.rooms.rows.get(&open.request.room)
    } else {
        s.data
            .selected_room(s.windows.get(which).panes.room_list.held())
    }
}

pub(crate) fn focus_key(pane: u64) -> String {
    if pane == crate::dialog::room::PANE {
        crate::dialog::SURFACE.into()
    } else {
        crate::holder::pane_key(pane)
    }
}

pub(crate) fn seek_at(s: &mut App, which: impl Which, pane: u64, room: &str, seq: Option<u64>) {
    s.windows.get_mut(which).panes.room_posts.seek.insert(
        pane,
        Seeking {
            room: room.into(),
            seq,
            reads: 0,
        },
    );
    s.wake_for_poll();
}

pub(crate) fn start_dialog(s: &mut App, which: impl Which, request: &Open) {
    let pane = crate::dialog::room::PANE;
    let state = &mut *s.windows.get_mut(which).panes.room_posts;
    let mut view = View::new(&request.room, false, false);
    view.opening = request.at.is_some();
    state.views.get_mut().insert(pane, view);
    state.seek.remove(&pane);
    state.older.remove(&pane);
    if request.at.is_some() {
        seek_at(s, which, pane, &request.room, request.at);
    }
}

pub(crate) fn begin_writing(s: &App, pane: u64, tx: &mut Tx) -> bool {
    if let Some(room) = send::writable(s, tx.window_key(), pane) {
        crate::ui::focus(tx, words_key(pane, &room.id));
        true
    } else {
        false
    }
}

pub(crate) fn can_write(s: &App, which: impl Which, pane: u64) -> bool {
    send::writable(s, which, pane).is_some()
}

/// The writable room whose pane draws its message box, not a notice for a pending room.
pub(crate) fn typing_room(s: &App, which: impl Which, pane: u64) -> Option<Room> {
    let room = send::writable(s, which, pane)?;
    let held = s.windows.get(which).panes.room_list.held();
    let pending = held.and_then(|id| s.data.room_pending_creates.entry(&s.data.rooms, id));
    (rules::before_room(&s.data.rooms, true).is_none() && pending.is_none()).then_some(room)
}

/// Where Room pane `pane` of the first window, the one a test opens, is
/// scrolled.
#[cfg(test)]
pub(crate) fn scroll_position(s: &App, pane: u64) -> Option<f32> {
    s.windows
        .first()
        .panes
        .room_posts
        .views
        .borrow()
        .get(&pane)
        .map(|view| view.position.get())
}

/// Where the card of the post keyed `post` (its row key, such as `post-4`)
/// is drawn, in whichever Room pane of the window shows it.
#[cfg(test)]
pub(crate) fn card_of(rt: &rune::Runtime<App>, post: &str) -> Option<[f32; 4]> {
    rt.elements()
        .into_iter()
        .find(|element| {
            !element.exiting
                && element
                    .key
                    .as_deref()
                    .and_then(|key| key.strip_prefix("room-card-")?.split_once('-'))
                    .is_some_and(|(pane, key)| pane.parse::<u64>().is_ok() && key == post)
        })
        .map(|element| element.rect)
}

/// Where Room pane `pane` of the window `which` is scrolled, and whether it
/// unfolds every post, for tests of two windows on one room.
#[cfg(test)]
pub(crate) fn view_in(s: &App, which: impl Which, pane: u64) -> Option<(f32, bool)> {
    let views = s.windows.get(which).panes.room_posts.views.borrow();
    views.get(&pane).map(|view| (view.position.get(), view.all))
}

pub(crate) fn moved(s: &mut App, which: impl Which, pane: u64) {
    let own = &mut s.windows.get_mut(which).panes.room_posts;
    let needed = pane == crate::dialog::room::PANE
        && own
            .views
            .borrow()
            .get(&pane)
            .is_some_and(|view| !view.moved.get());
    if needed && let Some(view) = own.views.get_mut().get_mut(&pane) {
        view.moved.set(true);
        view.shown += 1;
    }
}

/// The picked room's header, scrollable history, and resting message box.
pub fn pane(s: &InWindow, pane: u64) -> Option<Drawn> {
    let held = s.window().panes.room_list.held();
    if let Some(creation) = held.and_then(|id| s.data.room_pending_creates.entry(&s.data.rooms, id))
    {
        let unlisted_wait =
            s.data.room_pending_creates.unlisted(creation) && s.data.room_list_hub.is_some();
        let status =
            rules::shared::creation_delivery(creation, unlisted_wait, &s.data.room_dismissals);
        let pending_note = status
            .as_ref()
            .filter(|status| status.line == rules::shared::WAITING_FOR_HUB)
            .map_or(rules::shared::CREATING, |status| status.line.as_str());
        let mut view = notice(s, pane, Component::Room, pending_note);
        if matches!(
            creation.state,
            alfonso_core::wire::rooms::shared::WriteState::Rejected(_)
        ) && let Some(status) = status
        {
            view.body =
                shared::delivery(s, pane, "room-create", status, None, rules::shared::DISMISS);
        }
        return Some(view);
    }
    let picked = s.data.selected_room(held);
    if let Some(note) = rules::before_room(&s.data.rooms, picked.is_some()) {
        return Some(notice(s, pane, Component::Room, note));
    }
    let picked = picked?;
    let [_, height] = room(pane).unwrap_or([0., 400.]);
    Some(Drawn {
        body: room_body(s, pane, picked, height, None),
        count: None,
        bare: true,
        trailing: None,
        recessed: true,
        column: None,
    })
}

pub(crate) fn room_body(
    s: &InWindow,
    pane: u64,
    picked: &Room,
    height: f32,
    opened: Option<&Open>,
) -> El {
    let mut views = s.window().panes.room_posts.views.borrow_mut();
    // The read position moves from the poll, once the pane has been drawn
    // for this room: a new or reset view asks for one.
    let fresh = views.get(&pane).is_none_or(|view| view.room != picked.id);
    let view = views
        .entry(pane)
        .or_insert_with(|| View::new(&picked.id, false, false));
    if view.room != picked.id {
        *view = View::new(&picked.id, view.all, view.urgent);
    }
    view.height = height;
    let position = view.position.clone();
    let opening = view.opening;
    let up = view.scrolled_up && !view.opening;
    let shown = view.shown;
    let reached_at = view.reached.as_ref().map(|(_, at)| *at);
    let mut look = RowsLook::new(view, s.id());
    if let Some(opened) = opened {
        look.ring = opened.ring(view.moved.get());
        look.woke = opened
            .at
            .and_then(|at| opened.wake_line(at).map(|line| (at, line)));
    }
    let failure = view.failure.as_ref().map(|(reason, _)| reason.clone());
    let urgent = view.urgent;
    let pointed = view.pointed();
    let more = view.more;
    drop(views);
    let pointed = more
        .filter(|&seq| {
            s.windows
                .get(s.id())
                .menu
                .as_ref()
                .is_some_and(|menu| menu.anchored_to(&draw::more_key(pane, seq)))
        })
        .or(pointed);
    look.agree = send::writable(s, s.id(), pane)
        .is_some_and(|room| room.id == picked.id && posting::offers_agree(&room));
    look.agreeing = posting::agreeing(s.data.room_writes.pending(&picked.id)).collect();
    if fresh {
        s.wake_for_poll();
    }

    let id = &picked.id;
    let held = s.data.room_with_hub(id);
    let feed = (held.room.as_deref() == Some(id)).then_some(held);
    let history = feed.and_then(|feed| s.panes.room_posts.history(s, id, feed));
    // The bar of the post the pointer is on, drawn over the posts rather
    // than in the post's row, so pointing at another post builds no post
    // again and every other post carries no bar.
    let bar = history
        .as_ref()
        .zip(pointed)
        .and_then(|(history, seq)| draw::post_bar(s, pane, &look, &history.rows, seq));
    let reading_earlier = opening
        && opened.and_then(|opened| opened.at).is_some_and(|at| {
            history
                .as_ref()
                .zip(feed.and_then(|feed| feed.read.as_ref()?.as_ref().ok()))
                .is_some_and(|(history, read)| {
                    matches!(rules::seek(&history.keys, read, at), rules::Seek::Older)
                })
        });
    let note = if feed.is_some_and(RoomFeed::is_creating) {
        Some(rules::shared::CREATING)
    } else {
        rules::history_notice(feed, history.as_ref().is_some_and(|h| !h.rows.is_empty()))
    };
    let body = match (history, note) {
        // A room whose posts have been read and hold none, between the
        // room's header and its message box.
        (_, Some(rules::NOTHING_POSTED)) => {
            let key = format!("room-empty-{pane}");
            let room = super::empty_room(pane, &key, [0., 0.]);
            col()
                .key(key)
                .w_full()
                .grow(1.)
                .shrink()
                .min_h(0.)
                .child(super::empty(
                    &s.palette,
                    &crate::icons::MESSAGE_SQUARE,
                    &rules::no_posts(),
                    room,
                    |short| draw::quiet(s, short),
                ))
        }
        (_, Some(note)) => {
            if let Some(opened) =
                opened.filter(|_| rules::dialog::unreadable(&s.data.rooms, true, held).is_some())
            {
                crate::dialog::room::unreadable(s, note, opened.fallback.as_deref())
            } else {
                draw::quiet(s, note)
            }
        }
        (Some(history), None) => {
            let scope = viewport(pane, id);
            // The composer and the post list have independent rendering inputs.
            // The retained history and offset handles stay alive with the list;
            // their identities change if the pane starts using different ones.
            let inputs = (
                Rc::as_ptr(&history),
                &look,
                shown,
                reached_at.map(f32::to_bits),
                Rc::as_ptr(&position),
                &picked.title,
            );
            #[cfg(test)]
            let depth = crate::screen_tests::kept_rows::List::read_depth();
            let scroll = rune::memo::region_with(scope.clone(), inputs, || {
                #[cfg(test)]
                crate::screen_tests::kept_rows::List::Room.region_built(depth);
                let name = rules::list_name(picked);
                history_scroll(
                    s,
                    pane,
                    history,
                    look.clone(),
                    (shown, name),
                    position,
                    reached_at,
                )
            });
            let newest = alfonso_core::panes::newest::offered(Some(!up)).then(|| {
                super::newest::draw(
                    &s.palette,
                    "room-newest",
                    scope.clone(),
                    (alfonso_core::panes::newest::Conversation::Room, 0.),
                    move |s, tx| {
                        moved(s, tx.window_key(), pane);
                        super::newest::go(tx, scope.clone());
                    },
                )
            });
            let list = col()
                .w_full()
                .grow(1.)
                .shrink()
                .min_h(0.)
                .child(scroll)
                .children(newest);
            if let Some(note) =
                failure.or_else(|| reading_earlier.then(|| rules::earlier_label(true).into()))
            {
                col()
                    .w_full()
                    .grow(1.)
                    .shrink()
                    .min_h(0.)
                    .child(list)
                    .child(draw::seek_notice(s, note))
            } else {
                list
            }
        }
        (None, None) => unreachable!("an answered nonempty room has history"),
    };
    let mut chrome = rules::chrome(picked);
    if opened.is_some()
        && let rules::Footer::Closed { join, .. } = &mut chrome.footer
    {
        *join = false;
    }
    col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .children(
            opened
                .is_none()
                .then(|| draw::header(s, pane, picked, &chrome)),
        )
        .children(shared::repair(s, pane, picked))
        .child(body)
        .children(bar)
        .child(draw::footer(s, pane, picked, chrome.footer, urgent))
}

fn history_scroll(
    s: &InWindow,
    pane: u64,
    history: Rc<History>,
    look: RowsLook,
    (shown, name): (u64, String),
    position: Rc<Cell<f32>>,
    reached_at: Option<f32>,
) -> El {
    let window = s.id();
    let scope = viewport(pane, &look.room);
    let id = look.room.clone();
    let keys = history.clone();
    let count = history.rows.len();
    let revision = history.revision;
    let user_scroll = look.ring.and_then(|_| {
        s.window()
            .panes
            .room_posts
            .views
            .borrow()
            .get(&pane)
            .map(|view| view.user_scroll.clone())
    });
    let waker = user_scroll.as_ref().and_then(|_| s.poll_waker());
    let list = col()
        .key(post_list(pane, &id))
        .role("list")
        .label(name)
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows(
            count,
            ROW_GUESS,
            move |_: &App, i| Cow::Owned(keys.keys[i].clone()),
            move |s: &App, i| {
                #[cfg(test)]
                crate::screen_tests::kept_rows::List::Room.built();
                let drawn = draw::entry(s, pane, &look, &history.rows[i]);
                if i + 1 == count {
                    drawn.pb(LAST_GAP)
                } else {
                    drawn
                }
            },
        )
        .virtual_rows_version((revision, shown))
        // Keep the reach explicit, as the chat does: half a viewport of
        // posts is built on each side of sight, and the built range moves
        // once sight comes within a quarter viewport of its end. Rune's own
        // reach of two viewports on each side, once the list settled, built
        // about a hundred posts around a busy room's opened post, more than
        // the window's mounted element budget allows
        // (`screen_tests::mounted_budget`).
        .virtual_overscan(0.5, 0.25)
        .on_visible_rows(move |s: &mut App, visible| {
            // A window that has just closed can still lay out its last
            // frame; it keeps nothing.
            let seek_can_land = if let Some(view) = s
                .windows
                .live_mut(window)
                .and_then(|own| own.panes.room_posts.views.get_mut().get_mut(&pane))
            {
                let ready = view.visible.is_empty() && !visible.is_empty();
                view.visible = visible;
                ready
            } else {
                false
            };
            if seek_can_land && pane == crate::dialog::room::PANE {
                s.wake_for_poll();
            }
            false
        });
    let list = if let Some(at) = reached_at {
        let position = position.clone();
        list.on_drawn_layout_tx(move |s: &mut App, _, tx| {
            // A key that reached a link in a post keeps that link picked
            // until the posts scroll away from where it was reached; only
            // then is it let go.
            if position.get() == at
                || !s
                    .windows
                    .live_mut(window)
                    .is_some_and(|own| own.panes.room_posts.drop_link(pane))
            {
                tx.live_only();
            }
        })
    } else {
        list
    };
    col()
        .key(scope)
        .w_full()
        .grow(1.)
        .shrink()
        .min_h(0.)
        .scroll(ScrollSpec::stick_bottom())
        .scroll_fade(ScrollFade::strength(24.).linear().full_at(0.5))
        .on_selection_change(move |s: &mut App, change, tx| {
            if let Some(view) = s
                .windows
                .live_mut(window)
                .and_then(|own| own.panes.room_posts.views.get_mut().get_mut(&pane))
            {
                view.selected = change
                    .selection()
                    .map(|selection| selection.text().to_string())
                    .unwrap_or_default();
            }
            // The room only reads it when the person asks to quote.
            tx.live_only();
        })
        .on_scroll_offset(move |at| {
            let before = position.replace(at.offset[1]);
            if at.offset[1] != before
                && at.source == rune::ScrollSource::Direct
                && let Some(flag) = &user_scroll
                && !flag.replace(true)
                && let Some(wake) = &waker
            {
                wake();
            }
        })
        .on_at_bottom_if(move |s: &mut App, at_bottom| note_bottom(s, window, pane, at_bottom))
        // A short history sits against the composer rather than
        // leaving a gap between it and the newest post.
        .child(el().grow(1.))
        .child(list)
}

fn note_bottom(s: &mut App, window: WindowId, pane: u64, at_bottom: bool) -> bool {
    s.windows.live_mut(window).is_some_and(|own| {
        own.panes
            .room_posts
            .views
            .get_mut()
            .get_mut(&pane)
            .is_some_and(|view| std::mem::replace(&mut view.scrolled_up, !at_bottom) == at_bottom)
    })
}

/// The room picked in the one window a scene opens.
fn scene_room(s: &App) -> Option<&Room> {
    rooms::picked(&s.data.rooms, s.windows.scene().panes.room_list.held())
}

/// The id of the room picked in a scene's one window.
pub(crate) fn scene_room_id(s: &App) -> Option<String> {
    scene_room(s).map(|room| room.id.clone())
}

/// Writes `words` in the message box of the room picked, for a picture of
/// a draft, through the scene's window. Nothing is sent.
pub(crate) fn write_draft(s: &mut App, words: &str) {
    if let Some(room) = scene_room(s) {
        let id = room.id.clone();
        send::scene(s, &id, &[], words);
    }
}

/// Holds a post of `words` to the room picked as if the person had posted
/// it, for a picture of a post on its way, and gives it `outcome` where one
/// is given. Nothing is sent: the request is only kept, as a post's is
/// before it goes out.
pub(crate) fn scene_post(
    s: &mut App,
    words: &str,
    outcome: Option<alfonso_core::wire::rooms::EventFailure>,
) {
    let Some(room) = scene_room(s) else {
        return;
    };
    // The model's clock, so the picture is the same on every run.
    let params = alfonso_core::wire::rooms::post_params(
        &room.id,
        words,
        "scene",
        s.fleet_model().now,
        false,
    );
    let room = room.id.clone();
    let id = s
        .data
        .begin_room_send(alfonso_core::wire::Op::CoreRoomPost, params);
    if let Some(failure) = outcome {
        s.data.finish_room_send(&room, &id, Err(failure));
    }
    // A post that waits for its module shows its mark once it has waited a
    // while: the picture shows it then. What comes due is not sent.
    let writes = crate::shown::Shown::quiet(&mut s.data.room_writes);
    writes.due_retries(0.);
    writes.due_retries(alfonso_core::wire::unsent::MARK_AFTER.as_secs_f64());
    *s.data.room_rows_version += 1;
}

fn links_in_sight(s: &App, which: impl Which, pane: u64) -> Vec<links::Stop> {
    let views = s.windows.get(which).panes.room_posts.views.borrow();
    let Some(view) = views.get(&pane) else {
        return Vec::new();
    };
    if !host_room(s, which, pane).is_some_and(|room| room.id == view.room) {
        return Vec::new();
    }
    let feed = s.data.room_feed(&view.room);
    let Some(history) = s.panes.room_posts.history(s, &view.room, feed) else {
        return Vec::new();
    };
    links::stops(view.visible.clone().filter_map(|at| {
        let rules::Row::Post(post) = history.rows.get(at)? else {
            return None;
        };
        let (shown, _) = post.shown(&view.unfolded, view.all);
        Some((post.key(), draw::linked_post(s, post, &shown)))
    }))
}

fn step_link(s: &mut App, pane: u64, backwards: bool, tx: &mut Tx) {
    let stops = links_in_sight(s, tx.window_key(), pane);
    let own = &mut s.windows.get_mut(tx.window_key()).panes.room_posts;
    let Some(view) = own.views.get_mut().get_mut(&pane) else {
        return;
    };
    let at = view.position.get();
    let previous = view
        .reached
        .as_ref()
        .filter(|(_, then)| *then == at)
        .map(|(stop, _)| stop);
    let reached = links::step(stops, previous, backwards).map(|stop| (stop, at));
    if let Some((stop, _)) = &reached {
        tx.announce(&stop.text, rune::LiveRegion::Polite);
    }
    if view.reached != reached {
        view.reached = reached;
        view.shown += 1;
    }
}

fn follow_reached(s: &mut App, pane: u64, tx: &mut Tx) -> bool {
    let own = &mut s.windows.get_mut(tx.window_key()).panes.room_posts;
    let Some(view) = own.views.get_mut().get_mut(&pane) else {
        return false;
    };
    let Some((stop, at)) = view.reached.take() else {
        return false;
    };
    view.shown += 1;
    if at != view.position.get() {
        return false;
    }
    let room = view.room.clone();
    let author = author_of(s, &room, &stop.post);
    let href = stop.destination.clone();
    let open = move |s: &mut App, tx: &mut Tx| {
        open_link(s, pane, (&room, author.as_deref()), &href, tx);
    };
    crate::ui::links::follow(s, &stop.text, &stop.destination, open, tx);
    true
}

/// The Fonso that wrote the post named `post` in room `room`, when a Fonso
/// did.
fn author_of(s: &App, room: &str, post: &str) -> Option<String> {
    let history = s
        .panes
        .room_posts
        .history(s, room, s.data.room_feed(room))?;
    history.rows.iter().find_map(|row| match row {
        rules::Row::Post(held) if held.key() == post => held.who.agent.clone(),
        _ => None,
    })
}

/// Opens the link `href` of a post in room `room`, which the Fonso `author`
/// wrote when one did.
fn open_link(
    s: &mut App,
    pane: u64,
    (room, author): (&str, Option<&str>),
    href: &str,
    tx: &mut Tx,
) {
    let window = s.windows.id_of(tx.window_key());
    s.windows.get_mut(window).panes.room_posts.drop_link(pane);
    if let Some(seq) = alfonso_core::room_refs::post_of(href) {
        moved(s, window, pane);
        seek_at(s, window, pane, room, Some(seq));
    } else if !href.starts_with(alfonso_core::references::MENTION_PREFIX) {
        // The same way as a link anywhere else: a file opens in the reader,
        // a web address in the browser, and nothing leaves a window a
        // script drives.
        let origin = alfonso_core::panes::words::LinkOrigin {
            agent: author.map(str::to_owned),
            ..Default::default()
        };
        crate::panes::document::open_link(s, href, origin, None, tx);
    }
}

fn link_step(event: &KeyEvent) -> bool {
    matches!(&event.key, Key::Text(key) if matches!(key.as_str(), "f" | "F"))
        && event.mods
            == Mods {
                shift: event.mods.shift,
                ..Mods::default()
            }
}

/// Window keys are handled before the pane sees them, but still clear its selected link.
pub(crate) fn before_key(s: &mut App, event: &KeyEvent, tx: &Tx) {
    let pane = if crate::dialog::room::opened(s, tx.window_key()).is_some() {
        Some(crate::dialog::room::PANE)
    } else {
        *s.windows.get(tx.window_key()).focused_pane
    };
    if !link_step(event)
        && !(event.key == Key::Enter && event.mods == Mods::default())
        && let Some(pane) = pane
        && tx.focused() == Some(focus_key(pane).as_str())
    {
        let own = &mut s.windows.get_mut(tx.window_key()).panes.room_posts;
        own.drop_link(pane);
    }
}

/// A key pressed while the room holds the keyboard, not the message box.
pub fn key(s: &mut App, pane: u64, event: &KeyEvent, tx: &mut Tx) -> bool {
    let pane_focused = tx.focused() == Some(focus_key(pane).as_str());
    if pane_focused && link_step(event) {
        step_link(s, pane, event.mods.shift, tx);
        return true;
    }
    if event.mods != Mods::default() {
        return false;
    }
    match &event.key {
        // Agrees with a post, as its Agree button does: the one under the
        // pointer, else the one core's rule picks. A held key's repeats are
        // not presses, so they send nothing.
        // Only while the pane itself holds the keyboard: a key on a link
        // in a post, or typed in the message box, is that control's.
        _ if !pane_focused => {}
        Key::Text(t) if t == "a" => {
            if !tx.key_repeat() {
                send::agree_key(s, pane, tx);
            }
            return true;
        }
        Key::Text(t) if t == "q" => return send::quote(s, pane, None, tx),
        Key::Text(t) if t == "o" && pane != crate::dialog::room::PANE => {
            let held = s.windows.get(tx.window_key()).panes.room_list.held();
            let picked = rooms::picked(&s.data.rooms, held);
            if rules::before_room(&s.data.rooms, picked.is_some()).is_none()
                && let Some(room) = picked.filter(|room| rules::chrome(room).menu).cloned()
            {
                actions::open(s, tx.window_key(), pane, &room, true);
            }
            return true;
        }
        // Return goes back into the message box, the way back after Esc
        // left it, where the room has one.
        Key::Enter => {
            if follow_reached(s, pane, tx) {
                return true;
            }
            if begin_writing(s, pane, tx) {
                return true;
            }
        }
        _ => {}
    }
    let key = match &event.key {
        Key::Down => "down",
        Key::Up => "up",
        Key::PageDown => "pagedown",
        Key::PageUp => "pageup",
        Key::Home => "home",
        Key::End => "end",
        Key::Text(t) => t,
        _ => return false,
    };
    let window = s.windows.id_of(tx.window_key());
    let views = s.windows.get(window).panes.room_posts.views.borrow();
    let Some(view) = views.get(&pane) else {
        return false;
    };
    let Some(action) = rules::navigation(key, view.height) else {
        return false;
    };
    let scope = viewport(pane, &view.room);
    let room = view.room.clone();
    drop(views);
    if !matches!(action, rules::Navigation::FoldAll) {
        moved(s, window, pane);
    }
    match action {
        // By a distance, not to an offset: posts above the viewport that
        // were never built stand at an estimated height, and a move to an
        // offset shifts the posts in sight by the estimate's error when the
        // move builds and measures them.
        rules::Navigation::Scroll(by) => tx.scroll_by(scope, 0., by),
        rules::Navigation::Newest => super::newest::go(tx, scope),
        rules::Navigation::Oldest => {
            tx.scroll_to_y(scope, 0.);
            s.windows
                .get_mut(window)
                .panes
                .room_posts
                .older
                .insert(pane, room);
            s.wake_for_poll();
        }
        rules::Navigation::FoldAll => {
            let own = &mut s.windows.get_mut(window).panes.room_posts;
            if let Some(view) = own.views.get_mut().get_mut(&pane) {
                view.all = !view.all;
                view.shown += 1;
            }
        }
    }
    true
}

pub(crate) fn scene_repair_question(s: &mut App, room: &str) {
    s.panes.room_posts.repair.ask(room);
}

#[cfg(all(test, tests_in = "room_posts"))]
mod shared_tests;

/// Take an explicit older-page request and carry on following a post link.
/// Returns the rooms that want an older page and whether a mark or notice changed.
///
/// `shown` holds the room panes of the window whose frame this is. Each
/// window keeps its own panes' requests, so this takes only that window's:
/// another window's are served by its own poll, which can scroll it.
pub(crate) fn poll(s: &mut App, shown: &[u64], tx: &mut Tx) -> (HashSet<String>, bool) {
    let window = s.windows.id_of(tx.window_key());
    let mut redraw = send::screenshot::poll(s, shown, tx);
    // Every look here is through a shared borrow first: a mutable borrow of
    // the room's state is a write, and builds every room pane again.
    let state = crate::shown::Shown::quiet(&mut s.windows.get_mut(window).panes.room_posts);
    let asked = std::mem::take(&mut state.older);
    let seeks = std::mem::take(&mut state.seek);
    let clock = tx.clock();
    let modal = crate::dialog::room::PANE;
    let travelled = s
        .windows
        .get(window)
        .panes
        .room_posts
        .views
        .borrow()
        .get(&modal)
        .is_some_and(|view| view.user_scroll.replace(false));
    if travelled {
        moved(s, window, modal);
        redraw = true;
    }
    let ending: Vec<u64> = {
        let views = s.windows.get(window).panes.room_posts.views.borrow();
        shown
            .iter()
            .copied()
            .filter(|pane| {
                views.get(pane).is_some_and(|view| {
                    view.mark.is_some_and(|(_, until)| until <= clock)
                        || view
                            .failure
                            .as_ref()
                            .is_some_and(|(_, until)| *until <= clock)
                })
            })
            .collect()
    };
    for pane in ending {
        let state = &mut s.windows.get_mut(window).panes.room_posts;
        if let Some(view) = state.views.get_mut().get_mut(&pane) {
            if view.mark.is_some_and(|(_, until)| until <= clock) {
                view.mark = None;
                view.shown += 1;
                redraw = true;
            }
            if view
                .failure
                .as_ref()
                .is_some_and(|(_, until)| *until <= clock)
            {
                view.failure = None;
                redraw = true;
            }
        }
    }
    let held = s.windows.get(window).panes.room_list.held();
    let place = rooms::picked(&s.data.rooms, held)
        .filter(|_| shown.iter().any(|&pane| pane != modal))
        .cloned();
    let mut by_room: HashMap<String, (Room, Vec<u64>)> = HashMap::new();
    for &pane in shown {
        let picked = if pane == modal {
            host_room(s, window, pane)
        } else {
            place.as_ref()
        };
        if let Some(room) = picked {
            by_room
                .entry(room.id.clone())
                .or_insert_with(|| (room.clone(), Vec::new()))
                .1
                .push(pane);
        }
    }
    for (room, panes) in by_room.values() {
        redraw |= send::restore_draft(s, &room.id);
        send::poll(s, window, panes, room);
    }
    // Once the room has been shown, new activity in another room does not
    // change what the reader is looking at.
    if s.windows.get(window).panes.room_list.held().is_none()
        && let Some(room) = place
    {
        super::room_list::pick(s, window, room.id);
        redraw = true;
    }
    let mut older: HashSet<String> = asked
        .into_iter()
        .filter_map(|(pane, room)| {
            by_room
                .get(&room)
                .is_some_and(|(_, panes)| panes.contains(&pane))
                .then_some(room)
        })
        .collect();
    for room in &older {
        s.data.earlier_at_once(room);
    }
    for (pane, mut seeking) in seeks {
        let id = seeking.room.clone();
        if !by_room
            .get(&id)
            .is_some_and(|(_, panes)| panes.contains(&pane))
        {
            if pane == modal
                && crate::dialog::room::held(s, window)
                    .is_some_and(|opened| opened.request.room == id)
            {
                let own = &mut s.windows.get_mut(window).panes.room_posts;
                crate::shown::Shown::quiet(own).seek.insert(pane, seeking);
            }
            continue;
        }
        let feed = s.data.room_feed(&id);
        let history = s.panes.room_posts.history(s, &id, feed);
        let keys = history.as_ref().map_or(&[][..], |h| h.keys.as_slice());
        let mounted = s
            .windows
            .get(window)
            .panes
            .room_posts
            .views
            .borrow()
            .get(&pane)
            .is_some_and(|view| view.room == id && !view.visible.is_empty());
        let step = if let Some(seq) = seeking.seq {
            rules::seek_step(keys, feed, seq, seeking.reads)
        } else if mounted || matches!(feed.read, Some(Ok(_))) && keys.is_empty() {
            tx.scroll_to_bottom_instant(viewport(pane, &id));
            continue;
        } else {
            rules::SeekStep::Wait
        };
        let waiting = match step {
            rules::SeekStep::Wait => true,
            rules::SeekStep::Read(reads) => {
                if feed.older_request().is_some() {
                    seeking.reads = reads;
                    older.insert(id.clone());
                } else if let Some(at) = feed.older_retry_at()
                    && !feed.reading_older
                {
                    // Nothing else wakes the window for the next try.
                    tx.wake_after(at.saturating_duration_since(std::time::Instant::now()));
                }
                true
            }
            rules::SeekStep::Go(_) if !mounted => true,
            rules::SeekStep::Go(at) => {
                let own = &mut s.windows.get_mut(window).panes.room_posts;
                if let Some(view) = own.views.get_mut().get_mut(&pane) {
                    // On arrival leave some of the preceding conversation
                    // in sight; following an ordinary link still goes to the top.
                    let top = if view.opening { view.height * 0.34 } else { 0. };
                    tx.scroll_key_to(format!("{}/{}", post_list(pane, &id), keys[at]), top);
                    if !view.opening {
                        view.mark = seeking
                            .seq
                            .map(|seq| (seq, tx.clock() + rules::MARKED_FOR.as_secs_f64()));
                        tx.wake_after(rules::MARKED_FOR);
                    }
                    view.opening = false;
                    view.failure = None;
                    view.shown += 1;
                    redraw = true;
                }
                false
            }
            rules::SeekStep::Stop(reason) => {
                let own = &mut s.windows.get_mut(window).panes.room_posts;
                if let Some(view) = own.views.get_mut().get_mut(&pane) {
                    const NOTICE_FOR: std::time::Duration = std::time::Duration::from_secs(3);
                    tx.announce(reason.clone(), rune::LiveRegion::Polite);
                    view.opening = false;
                    let until = if pane == modal {
                        f64::INFINITY
                    } else {
                        tx.wake_after(NOTICE_FOR);
                        tx.clock() + NOTICE_FOR.as_secs_f64()
                    };
                    view.failure = Some((reason, until));
                    redraw = true;
                }
                false
            }
        };
        if waiting {
            let own = &mut s.windows.get_mut(window).panes.room_posts;
            crate::shown::Shown::quiet(own).seek.insert(pane, seeking);
        }
    }
    (older, redraw)
}

#[cfg(all(test, tests_in = "room_posts"))]
mod action_tests;
#[cfg(all(test, tests_in = "room_posts"))]
mod send_tests;
#[cfg(all(test, tests_in = "room_posts"))]
mod tests;
#[cfg(all(test, tests_in = "room_posts"))]
mod window_tests;
