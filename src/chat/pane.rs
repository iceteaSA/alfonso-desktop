//! The chat pane: a list that follows its end. An Alfonso's chat and a quick
//! session's have a message box and four levels of detail; a run's
//! transcript is read-only.
//!
//! The list builds only the rows near what is in sight, so a chat of
//! thousands of rows costs what its screenful costs.
//!
//! The chat says when it wants history from before its first message: while
//! its first rows are in or near sight. Who reads it is the window's state.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::{Arc, Weak};

use alfonso_chat::list::shared::Kind;
use alfonso_core::model::Agent;
use alfonso_core::pane_keys::CHAT_SCROLL_STEP;
use alfonso_core::panes::chat_files::WAITING_FOR_FILE;
use alfonso_core::panes::chat_start;
use alfonso_core::panes::newest::Conversation;
use alfonso_core::wire::quick_chat::QuickChatKey;
use alfonso_core::wire::start_status::StartStatus;
use alfonso_core::wire::stop::{STOP_TOOLTIP, StopControl};
use alfonso_core::wire::transcript::NotReadable;
use rune::{
    Align, Color, Cursor, El, GrowthSpec, Key, KeyEvent, Mods, Phase, ScrollSpec, TextStyle, Tx,
    WheelEvent, col, el, row, text,
};
use rune_kit::{ScrollBar, TextArea};

use super::binding::ChatBinding;
use super::chat_ref::{ChatRef, Drawn};
use super::draw::{Around, Tones, chat_row};
use super::items::{Does, Entry, Item, Pinned};
use super::levels::{Level, ResolvedDetail, View, Width};
use super::ring::{Controls, Ring, Stops};
use super::rows::{self, Held, List, Parts, Row, Steps, ViewChange, What};
use super::subject::Subject;
use crate::icons;
use crate::panes::newest;
use crate::shown::Shown;
use crate::state::{App, ChatLook, InWindow, Which, WindowId};
use crate::ui::icon;
use crate::ui::scale::{self, CONTROL_REGULAR, RADIUS_CARD, S2, S4, S6, S8, S10, S12};

#[cfg(test)]
mod checked;
pub(crate) mod listed;
pub(crate) mod place;
mod shared;
mod shown_rows;

use listed::Listed;
pub(crate) use shared::PartsNow;
use shared::{Shared, SharedParts};
use shown_rows::{Sendable, next_look};

/// A pane narrower than this has no room for a row's fixed columns, and
/// the chat keeps closer to its sides.
pub(super) const NARROW: f32 = 520.;

/// The gap in the message box's bottom row between what stands after the
/// paperclip (the model, the plan mark) and the microphone and Send. It
/// fills the remaining width, with a minimum of `COMPOSER_GAP_LEAST`.
pub(super) const COMPOSER_GAP: &str = "composer-gap";
pub(super) const COMPOSER_GAP_LEAST: f32 = 4.;

/// A guess at a row's height before it is measured. The list corrects
/// itself as rows come into sight, without moving what is in sight.
const ROW_GUESS: f32 = 44.;

/// A chat of the design's samples, once for each Fonso without a session of its own
/// and the same for every pane that shows it. Every other chat is drawn from its
/// list. How a pane shows it is its own ([`PaneChat`]): a chat has no level, no
/// opened parts and no place somebody reads at.
pub struct Chat {
    /// What the chat holds, and after it the person's messages it doesn't
    /// hold yet ([`Chat::set_sent`]).
    items: Arc<Vec<Item>>,
    /// How many of `items` the chat itself holds: the rest, at the end, are
    /// the person's messages on their way or not delivered.
    held: usize,
    /// The parts `items` are laid out in, as every pane on the chat makes
    /// its rows from them.
    shared: Shared,
    /// The level the chat was made to be shown at: the one a design sample
    /// illustrates, which its panes show until the person picks another.
    pub(crate) made_at: Level,
    /// Whether the Alfonso, or whoever else answers in the chat, works.
    live: bool,
    /// How long the turn has run, in words; empty while none runs.
    elapsed: String,
    /// The words of the line at the chat's end.
    doing: String,
    /// Which parts the keyboard's ring can act on besides those the rows
    /// name themselves.
    controls: Arc<Controls>,
    /// The items and ask records last used to decide which reply cards can open.
    ring_inputs: Option<(Weak<Vec<Item>>, u64, bool)>,
    pub recorded: bool,
}

/// The query each resumed web search row names in place of its own title,
/// by the row's id. Only rows whose stored record names a query are here.
pub type Titles = std::collections::BTreeMap<String, String>;

/// What one pane shows and which parts the person opened, independent of
/// any other view of the same messages.
pub struct PaneChat {
    stream: alfonso_core::panes::reply_text::Stream,
    pub(crate) subject: String,
    pub level: Level,
    pub width: Width,
    settings: View,
    /// Whether the rows are made at `settings`.
    settled: bool,
    /// The chat's parts, the same ones the chat has. None are kept for a chat
    /// that is one list: [`App::chat_parts`] gives those.
    parts: SharedParts,
    /// What it keeps of a chat that is one list.
    listed: Option<Listed>,
    /// Whether the chat holds anything, shown or not.
    any: bool,
    /// The number of the chat's last change that the rows are made from.
    taken: u64,
    /// The rows as the parts and the settings make them, with what the
    /// person did to each stretch.
    view: Steps,
    /// What the person did to each stretch, true for open, for a new view to
    /// begin with, where the one held belongs to other parts than the chat's.
    anew: Option<HashMap<Arc<str>, bool>>,
    /// The choices the view has to forget the next time the rows are made.
    forgotten: Vec<Arc<str>>,
    /// The same rows as the list on screen has them.
    list: List,
    /// Another number whenever something changes that every row can draw: the
    /// settings, the width, the titles of resumed searches. No two panes ever
    /// have the same. What only some rows draw goes to those rows.
    look: u64,
    /// The pane's own number, which it never changes.
    born: u64,
    /// How often the chat brought or changed rows while the pane showed it.
    arrivals: u64,
    /// How often the person changed what the pane shows of its chat: its level,
    /// or what is open in it. A chat whose list is another one by now, because its
    /// Fonso moved, counts here, too. Such a change lands at once, also while
    /// something that arrived still glides in.
    turned: u64,
    sendable: Sendable,
    /// The pieces of thinking the person opened whole.
    unfolded: HashSet<String>,
    /// Quotes whose open state the reader changed, keyed by the line they belong to.
    said_toggles: HashSet<String>,
    ring: Ring,
    /// The keyboard stops from before the change being made, while the ring
    /// may have to go to another one.
    stops_before: Option<Stops>,
    controls: Arc<Controls>,
    /// Whether the Alfonso works, and whether the rows are made for it.
    live: bool,
    works: bool,
    /// How long the turn has run. Only the line that says so reads it.
    elapsed: Shown<String>,
    /// What the line at the chat's end names while the Alfonso works and the
    /// chat hides its work: the running call's words, without the line's
    /// trailing ellipsis ([`alfonso_core::wire::transcript::moving_words`]).
    /// Only that line reads it.
    doing: Shown<String>,
    /// What resumed web search rows name in place of their own titles
    /// ([`Chat::set_titles`]).
    titles: Arc<Titles>,
    /// The places of the rows in sight. Each entry of a block of calls is a
    /// row.
    seen: Range<usize>,
    /// The place of the first row of the block the first of them is in.
    seen_block: usize,
    #[cfg(test)]
    built_rows: std::cell::Cell<usize>,
}

/// The moving line's words while no call is known to run, in the shared
/// chat library's wording.
fn thinking() -> String {
    use alfonso_core::wire::transcript::{NoFacts, moving_words};
    moving_words(None, &NoFacts)
}

/// One unsent message per Alfonso, regardless of the pane or the window it
/// is edited in. Each window edits the words through editors of its own
/// (`state::window::boxes`); this is what they all show.
#[derive(Default)]
pub(crate) struct Composer {
    /// The words and quotes. Changed only through the app's chat draft
    /// functions (`state::chat_drafts`), which bring every window's editors
    /// along.
    pub(crate) draft: alfonso_core::drafts::Shared,
    pub files: alfonso_core::panes::chat_files::ChatFiles,
}

impl Composer {
    pub(crate) fn new(draft: alfonso_core::drafts::Draft) -> Self {
        Self {
            draft: alfonso_core::drafts::Shared::new(draft),
            files: Default::default(),
        }
    }

    /// The staged files, to change: a change to them is a new revision of
    /// the draft, as one to its words is.
    pub(crate) fn files_mut(&mut self) -> &mut alfonso_core::panes::chat_files::ChatFiles {
        self.draft.touch();
        &mut self.files
    }

    /// Whether the message box holds something to send: words, a quote or a
    /// file. Such a draft puts Send in the place where Stop stands while a
    /// turn runs.
    pub(crate) fn has_message(&self) -> bool {
        self.files
            .has_message(!self.draft.quotes.is_empty() || !self.draft.text.trim().is_empty())
    }
}

impl Chat {
    pub(crate) fn has_items(&self) -> bool {
        !self.items.is_empty()
    }

    /// One of the built-in sample's chats at `level`. Its line names the call its
    /// sample marks running, as a real chat's names the call its reader says runs.
    pub fn from_sample(design: super::sample::Sample, level: Level) -> Chat {
        let mut chat = Self::new(design.items, design.live, design.elapsed, level);
        if let Some(doing) = design.doing {
            chat.set_doing(doing);
        }
        chat
    }

    pub fn new(items: Vec<Item>, live: bool, elapsed: String, level: Level) -> Chat {
        let mut chat = Chat {
            held: 0,
            items: Arc::default(),
            shared: Shared::default(),
            made_at: level,
            live,
            elapsed,
            doing: thinking(),
            controls: Arc::default(),
            ring_inputs: None,
            recorded: false,
        };
        chat.take_items(items, live);
        chat
    }

    /// The chat over the parts that the maker of a list made of the same items. They
    /// say of which message each is, which items alone don't.
    pub(crate) fn over(self, parts: &super::rows::Parts) -> Self {
        self.shared.parts.put(parts.clone());
        self
    }

    /// Takes the chat's own items, with the person's messages on their way
    /// after them, for the panes to take. Returns whether that changes
    /// anything a pane could show.
    pub(crate) fn take_items(&mut self, items: Vec<Item>, live: bool) -> bool {
        let held = items.len();
        let mut items = items;
        items.extend(self.items[self.held..].iter().cloned());
        let changed = self.shared.take(&items, held, live);
        if changed || self.items.is_empty() != items.is_empty() {
            self.items = Arc::new(items);
            self.held = held;
        }
        changed
    }

    pub(crate) fn sync_ring_controls(
        &mut self,
        has_alfonso: bool,
        calls: &crate::shown::Shown<alfonso_core::wire::ask_calls::AskCalls>,
    ) {
        use crate::shown::Shown;
        let version = Shown::version(calls);
        self.sync_controls(has_alfonso, version, |items| {
            Controls::from_chat(items, has_alfonso, Shown::peek(calls))
        });
    }

    fn sync_controls(
        &mut self,
        has_alfonso: bool,
        version: u64,
        controls: impl FnOnce(&[Item]) -> Controls,
    ) {
        if self
            .ring_inputs
            .as_ref()
            .is_some_and(|(items, seen, had_alfonso)| {
                items.as_ptr() == Arc::as_ptr(&self.items)
                    && *seen == version
                    && *had_alfonso == has_alfonso
            })
        {
            return;
        }
        let controls = controls(&self.items);
        if *self.controls != controls {
            self.controls = Arc::new(controls);
        }
        self.ring_inputs = Some((Arc::downgrade(&self.items), version, has_alfonso));
    }

    /// Gives the chat other items. Each pane follows at its next
    /// [`PaneChat::sync`], and keeps what the person opened and picked in it.
    #[cfg(test)]
    pub(crate) fn replace(&mut self, items: Vec<Item>, live: bool, elapsed: String) {
        self.take_items(items, live);
        self.live = live;
        self.elapsed = elapsed;
    }

    /// The turn is over and nothing else changed, as [`Self::replace`]
    /// leaves the chat when the data layer reports the same items at rest.
    #[cfg(test)]
    pub(crate) fn end_turn(&mut self) {
        self.live = false;
    }

    /// Shows `sent` at the chat's end: the person's messages that are on
    /// their way or were not delivered, oldest first, in place of those
    /// shown before. Returns whether that changed anything.
    pub fn set_sent(&mut self, sent: Vec<Item>) -> bool {
        if self.items[self.held..] == sent[..] {
            return false;
        }
        let items = Arc::make_mut(&mut self.items);
        items.truncate(self.held);
        items.extend(sent);
        self.shared.take(&self.items, self.held, self.live);
        true
    }

    #[cfg(test)]
    pub fn set_elapsed(&mut self, elapsed: String) {
        self.elapsed = elapsed;
    }

    /// Says what the Alfonso does.
    pub fn set_doing(&mut self, doing: String) {
        self.doing = doing;
    }

    #[cfg(test)]
    pub fn shows_doing(&self, doing: &str) -> bool {
        self.doing == doing
    }

    /// The last change card in a sample chat, for scenes that open it directly.
    pub(crate) fn newest_changes(&self) -> Option<Arc<alfonso_core::wire::transcript::SayMedia>> {
        self.items.iter().rev().find_map(|item| match item {
            Item::Changes(changes) => changes.media.clone(),
            _ => None,
        })
    }
}

impl PaneChat {
    /// The name of the first row that shows message `message`, by the record
    /// of which message each row came from; none when no row does. A block of
    /// calls that holds work of several messages shows each of them, and goes
    /// by its first row. The line of a shut stretch shows the messages folded
    /// under it.
    pub(crate) fn row_for(&self, message: &str, parts: &Parts) -> Option<&str> {
        let at = self.place_of(message, parts)?;
        let held = self.list.get(self.list.block_start(at))?;
        Some(&held.name)
    }

    /// The place of the first row that shows message `message`.
    fn place_of(&self, message: &str, parts: &Parts) -> Option<usize> {
        let came = parts
            .iter()
            .filter(|part| part.origin.as_deref() == Some(message));
        let place = |part: &str| self.list.place(&self.view.row_of(parts, part)?.key);
        came.filter_map(|part| place(part.what.id())).min()
    }

    /// [`Self::row_for`], where a stretch folded away with the message opens
    /// first, so the row is the message's own.
    pub(crate) fn show_message(&mut self, message: &str, parts: &Parts) -> Option<String> {
        let name = self.row_for(message, parts)?.to_owned();
        let at = self.place_of(message, parts)?;
        let row = &self.list.get(at)?.row;
        if !matches!(row.what, What::Line { open: false, .. }) {
            return Some(name);
        }
        let key = row.key.clone();
        self.toggle_stretch(&key, parts);
        self.row_for(message, parts)
            .map(str::to_owned)
            .or(Some(name))
    }

    /// The row of the part `part`, which opens first where it is folded away.
    pub(crate) fn show_part(&mut self, part: &str, parts: &Parts) -> Option<String> {
        let row = self.view.row_of(parts, part)?;
        if matches!(row.what, What::Line { open: false, .. }) {
            let line = row.key.clone();
            self.toggle_stretch(&line, parts);
        }
        self.row_of_part(part, parts).map(str::to_owned)
    }

    /// The id of the message the item or work entry keyed `key` was made
    /// from, exactly as recorded: within a row holding several messages,
    /// each entry keeps its own.
    pub(crate) fn origin_of<'a>(&'a self, key: &str, parts: &'a Parts) -> Option<&'a str> {
        parts.get(key)?.origin.as_deref()
    }

    /// The parts it holds itself, those of a chat that isn't one list.
    pub(crate) fn own_parts(&self) -> PartsNow<'_> {
        PartsNow::Held(self.parts.get())
    }

    /// Where the row with this key or this name stands in this pane.
    pub(crate) fn row_index(&self, key: &str) -> Option<usize> {
        self.list.named(key).or_else(|| self.list.place(key))
    }

    /// Whether the row named `next` is the one named `row`, or the one right
    /// after it. A block of calls counts as one row.
    pub(crate) fn follows(&self, row: &str, next: &str) -> bool {
        let block = |row| self.list.block_start(row);
        let rows = self.row_index(row).zip(self.row_index(next));
        rows.is_some_and(|(row, next)| {
            let next = block(next);
            next == block(row) || next == self.list.block_end(row)
        })
    }

    /// The name of the first row the list last said was in sight, for a block
    /// of calls its first one.
    pub(crate) fn first_in_sight(&self) -> Option<&str> {
        let held = self.list.get(self.list.block_start(self.seen.start))?;
        Some(&held.name)
    }

    /// The calls that name a view in the stretch lines the list last said
    /// were in sight. A line above or below the screen gives none until it
    /// scrolls into sight.
    pub(crate) fn lines_in_sight(&self, parts: &Parts) -> Vec<Arc<Pinned>> {
        let end = self.seen.end.min(self.list.len());
        let start = self.seen.start.min(end);
        let rows = self.list.rows()[start..end].iter();
        rows.filter(|held| matches!(held.row.what, What::Line { .. }))
            .flat_map(|held| self.view.calls_under(parts, &held.row.key))
            .cloned()
            .collect()
    }

    /// When the running calls in sight began, in Unix milliseconds, where that is
    /// known.
    pub(crate) fn running_in_sight(&self) -> impl Iterator<Item = i64> {
        let end = self.seen.end.min(self.list.len());
        let rows = self.list.rows().get(self.seen.start.min(end)..end);
        let rows = rows.unwrap_or_default().iter();
        rows.filter_map(|held| match &held.row.what {
            What::Entry(entry) => match &**entry {
                Entry::Call(call) => call.running_since(),
                _ => None,
            },
            _ => None,
        })
    }

    /// Whether the pane's chat held anything when the pane last took it.
    pub(crate) fn holds_anything(&self) -> bool {
        self.any
    }

    pub(crate) fn new(subject: String, detail: ResolvedDetail, view: View) -> Self {
        Self {
            stream: Default::default(),
            subject,
            level: detail.level,
            width: detail.width,
            view: Steps::new(view.clone()),
            settings: view,
            settled: true,
            parts: SharedParts::default(),
            listed: None,
            any: false,
            taken: 0,
            anew: None,
            forgotten: Vec::new(),
            list: List::default(),
            look: next_look(),
            born: next_look(),
            arrivals: 0,
            turned: 0,
            sendable: Sendable::default(),
            unfolded: HashSet::new(),
            said_toggles: HashSet::new(),
            ring: Ring::default(),
            stops_before: None,
            controls: Arc::default(),
            live: false,
            works: false,
            elapsed: Shown::default(),
            doing: Shown::new(thinking()),
            titles: Arc::default(),
            seen: 0..0,
            seen_block: 0,
            #[cfg(test)]
            built_rows: std::cell::Cell::new(0),
        }
    }

    /// Updates only the projection or drawing settings that changed, while
    /// keeping the pane's toggles and read position for the same subject.
    pub(crate) fn sync(&mut self, chat: &Chat, detail: ResolvedDetail, view: View) -> Synced {
        let different_controls = self.controls != chat.controls;
        if different_controls {
            self.set_controls(chat.controls.clone());
        }
        let changed = self.set_detail_inner(detail, view);
        let different_items =
            !self.parts.same(&chat.shared.parts) || self.taken != chat.shared.number();
        let different_live = self.live != chat.live;
        if different_items || changed.0 || different_live {
            self.live = chat.live;
            if !self.live {
                self.stream.clear();
            }
            self.take(&chat.shared);
            #[cfg(test)]
            self.check(&chat.shared, &chat.items);
        }
        // The line at the chat's end reads these, and no other row, so a
        // pane without that line isn't drawn again for them.
        let mut different_lines = false;
        for (own, words) in [
            (&mut self.elapsed, &chat.elapsed),
            (&mut self.doing, &chat.doing),
        ] {
            if Shown::peek(own) != words {
                own.clone_from(words);
                different_lines = true;
            }
        }
        let pane =
            different_items || different_controls || different_live || changed.0 || changed.1;
        Synced {
            pane,
            any: pane || different_lines,
        }
    }

    /// Which pane this is and how far it has followed its chat, to tell what
    /// arrives in a chat on screen from a chat that is put there.
    pub(crate) fn arrivals(&self) -> (u64, u64) {
        (self.born, self.arrivals)
    }

    /// How often the person changed what it shows.
    pub(crate) fn turned(&self) -> u64 {
        self.turned
    }

    pub(crate) fn set_detail(&mut self, detail: ResolvedDetail, view: View, parts: &Parts) -> bool {
        let (level, width) = self.set_detail_inner(detail, view);
        if level {
            self.make_rows(parts);
        }
        level || width
    }

    /// Has the chat drawn at this level and width. The rows follow when it next
    /// takes its chat ([`Self::take_drawn`]).
    pub(crate) fn set_shown(&mut self, detail: ResolvedDetail, view: View) -> bool {
        let (level, width) = self.set_detail_inner(detail, view);
        level || width
    }

    /// [`Self::set_detail`] where it holds its parts itself.
    pub(crate) fn set_own_detail(&mut self, detail: ResolvedDetail, view: View) -> bool {
        let parts = self.parts.clone();
        self.set_detail(detail, view, &parts.get())
    }

    /// Hands `edit` the reader and the parts it holds itself.
    pub(crate) fn edit_with_own_parts(&mut self, edit: impl FnOnce(&mut Self, &Parts)) {
        let parts = self.parts.clone();
        edit(self, &parts.get());
    }

    /// The reader of a chat that is one list.
    pub(crate) fn of_list(
        subject: String,
        detail: ResolvedDetail,
        view: View,
        draws: alfonso_chat::list::screens::Draws,
    ) -> Self {
        Self {
            listed: Some(Listed::new(draws)),
            ..Self::new(subject, detail, view)
        }
    }

    fn set_controls(&mut self, controls: Arc<Controls>) {
        self.hold_ring();
        self.controls = controls;
        let before = self.stops_before.take();
        self.follow_ring(before);
    }

    fn set_detail_inner(&mut self, detail: ResolvedDetail, view: View) -> (bool, bool) {
        let level_changed = self.level != detail.level;
        let settings_changed = self.settings != view;
        let width_changed = self.width != detail.width;
        self.level = detail.level;
        self.width = detail.width;
        self.turned += u64::from(level_changed || settings_changed || width_changed);
        if width_changed {
            self.look = next_look();
        }
        if level_changed {
            self.keep_chosen(|_| false);
            if let Some(listed) = &mut self.listed {
                let kept = |id: &str| self.unfolded.contains(id) || self.said_toggles.contains(id);
                listed.forget_folded(kept);
            }
        }
        if level_changed || settings_changed {
            self.set_settings(view);
        }
        (level_changed || settings_changed, width_changed)
    }

    pub(crate) fn sees(&self, visible: &Range<usize>) -> bool {
        self.seen == *visible
    }

    /// Only the visible notes need names. The transcript can contain
    /// thousands of older replies, and the window polls while text streams.
    pub(crate) fn fallback_models(&self) -> impl Iterator<Item = &str> {
        let rows = self.list.rows().get(self.seen.clone()).unwrap_or_default();
        rows.iter()
            .filter_map(item_of)
            .filter_map(|item| match item {
                Item::Line(line) => line.models.as_ref(),
                _ => None,
            })
            .flat_map(|models| [models.requested.as_str(), models.answered.as_str()])
    }

    /// Records which rows are in sight and returns whether the range changed.
    pub fn saw(&mut self, visible: Range<usize>) -> bool {
        let changed = self.seen != visible;
        self.seen = visible;
        self.seen_block = self.list.block_start(self.seen.start);
        self.note_sight();
        changed
    }

    /// The keys of the rows the list draws, in order, for tests that look
    /// for a row on the screen.
    #[cfg(test)]
    pub fn row_keys(&self) -> Vec<String> {
        let rows = self.list.rows().iter();
        rows.map(|held| held.row.key.to_string()).collect()
    }

    /// The rows the list draws, in order, for tests that check what is on
    /// the screen rather than the items the rows are made from.
    #[cfg(test)]
    pub(crate) fn drawn_rows(&self) -> impl Iterator<Item = &Row> {
        self.list.rows().iter().map(|held| &held.row)
    }

    #[cfg(test)]
    pub(crate) fn stretch_open(&self, id: &str) -> Option<bool> {
        match self.list.row(id)?.row.what {
            What::Line { open, .. } => Some(open),
            _ => None,
        }
    }

    #[cfg(test)]
    pub(crate) fn built_rows(&self) -> usize {
        self.built_rows.get()
    }

    /// The rows the list last said were in sight, for the same tests.
    #[cfg(test)]
    pub fn in_sight(&self) -> Range<usize> {
        self.seen.clone()
    }

    /// How many parts the person opened or shut.
    #[cfg(test)]
    pub(crate) fn opened_parts(&self) -> usize {
        self.chosen().len() + self.unfolded.len()
    }

    pub(crate) fn pick_ring(&mut self, id: Option<String>) -> bool {
        let stop = id.and_then(|id| self.stops().picked(&self.list, &id));
        self.ring.pick(stop)
    }

    #[cfg(test)]
    pub(crate) fn ring_in_sight(&self, id: &str, pane: u64) -> bool {
        self.stop_in_sight(id, &Subject::Alfonso(self.subject.clone()).viewport(pane))
    }

    /// Whether the stop `id` is in sight in this viewport.
    fn stop_in_sight(&self, id: &str, viewport: &str) -> bool {
        let target = self.stops().target(id);
        target.is_some_and(|target| self.ring.in_sight((id, target.row), &self.seen, viewport))
    }

    /// Brings the stop `id` into sight.
    fn reveal_stop(&self, id: &str, viewport: String, tx: &mut Tx) {
        if let Some(target) = self.stops().target(id)
            && let Some(held) = self.list.get(target.row)
        {
            let row = (target.row, held);
            self.ring.reveal(id, row, &self.seen, viewport, tx);
        }
    }

    /// The name of the row the stop `id` is in, while the chat has that stop.
    pub(super) fn stop_row(&self, id: &str) -> Option<&str> {
        let target = self.stops().target(id)?;
        Some(&self.list.get(target.row)?.name)
    }

    /// Brings the stop `id` into sight in `viewport`, which the chat may not
    /// have been laid out in yet.
    pub(super) fn show_stop(
        &self,
        id: &str,
        positions: &super::ring::Positions,
        viewport: String,
        tx: &mut Tx,
    ) {
        self.ring.remember_viewport(positions, &viewport);
        self.reveal_stop(id, viewport, tx);
    }

    pub(crate) fn ringed(&self) -> Option<&str> {
        self.ring.picked()
    }

    /// What the ringed stop is, when the ring is on one.
    pub(super) fn ringed_kind(&self) -> Option<&alfonso_core::panes::chat_ring::Kind<String>> {
        self.ring.picked_stop().map(|picked| &picked.kind)
    }

    pub(crate) fn last_stop(
        &self,
        is: impl Fn(&alfonso_core::panes::chat_ring::Kind<String>) -> bool,
    ) -> Option<&str> {
        self.stops()
            .rules
            .iter()
            .rfind(|stop| is(&stop.kind))
            .map(|stop| stop.id.as_str())
    }

    pub(crate) fn reveal_ring_when_laid_out(&self, s: &App, which: impl Which, pane: u64) {
        self.ring.reveal_when_laid_out(
            &s.windows.get(which).chat_ring_positions,
            &Subject::Alfonso(self.subject.clone()).viewport(pane),
        );
    }

    /// Shows the chat at `level`. What the person opened or shut at another
    /// level is forgotten: a level says how each stretch stands.
    #[cfg(test)]
    pub fn pick(&mut self, level: Level) {
        if level == self.level {
            return;
        }
        let detail = ResolvedDetail {
            level,
            width: self.width,
        };
        // Another level shows other rows of the same history, so reads that
        // added no row at the old level say nothing about this one.
        let parts = self.parts.clone();
        self.set_detail(detail, level.view(), &parts.get());
    }

    /// A press on the line of stretch `id`: opens it if it is shut, and
    /// shuts it if it is open.
    pub fn toggle_stretch(&mut self, id: &str, parts: &Parts) {
        self.turned += 1;
        let line = self.list.row(id).map(|held| &held.row);
        let Some(Row {
            key,
            what: What::Line { open, .. },
            ..
        }) = line
        else {
            return;
        };
        let (key, open) = (key.clone(), !open);
        self.remember_folded(&key);
        self.make_rows(parts);
        self.change(ViewChange::Opened { key, open }, parts);
        self.make_rows(parts);
    }

    /// A press on the piece of thinking `id`: shows it whole, or folds it
    /// to its first lines again.
    pub fn toggle_thinking(&mut self, id: &str, parts: &Parts) {
        self.turned += 1;
        if !self.unfolded.remove(id) {
            self.unfolded.insert(id.to_string());
        }
        self.remember_folded(id);
        self.redraw(id, parts);
    }

    pub fn toggle_said(&mut self, id: &str, parts: &Parts) {
        self.turned += 1;
        if !self.said_toggles.remove(id) {
            self.said_toggles.insert(id.to_string());
        }
        self.remember_folded(id);
        self.redraw(id, parts);
    }

    /// The person opened or folded the part `id`, which its row draws.
    fn redraw(&mut self, id: &str, parts: &Parts) {
        let row = self.view.row_of(parts, id);
        if let Some(row) = row {
            self.list.redraw(&row.key);
        }
        self.follow_ring(None);
    }

    pub fn toggle_newest_said(&mut self, parts: &Parts) {
        let mut items = self.list.rows().iter().rev().filter_map(item_of);
        let id = items.find_map(|item| match item {
            Item::Line(line) if line.said.is_some() => Some(line.id.clone()),
            _ => None,
        });
        if let Some(id) = id {
            self.toggle_said(&id, parts);
        }
    }
}

#[cfg(test)]
thread_local! {
    /// Whether what arrives in a chat glides in, as it does in a window. Off
    /// in a test unless it follows the rows: the others look at a chat, or
    /// press something in it, in the very frame after a change.
    pub(crate) static ARRIVALS_GLIDE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The key of the list of pane `pane`'s rows.
pub(crate) fn rows_key(pane: u64) -> String {
    format!("rows-{pane}")
}

/// What a pane took from its chat at a poll.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Synced {
    /// Something the pane is built from.
    pub pane: bool,
    /// Anything at all, words that only one row reads among it.
    pub any: bool,
}

/// The item a row shows, if it shows one.
fn item_of(held: &Held) -> Option<&Item> {
    match &held.row.what {
        What::Item(item) => Some(item),
        _ => None,
    }
}

/// A quick session's chat in pane `pane`, which its window's visit draws:
/// its rows and its message box, or in place of the rows why there are none.
pub(crate) fn quick_pane(
    s: &InWindow,
    pane: u64,
    chat: &QuickChatKey,
    binding: &ChatBinding,
) -> El {
    let subject = Subject::quick(chat);
    let shown = reader(s, pane, subject).unwrap_or_else(|| {
        beside_box(
            super::quick::nothing_yet(s),
            pane,
            binding,
            s,
            |side, column| super::quick::composer(s, pane, side, column, &Tones::of(&s.palette)),
        )
    });
    let look = s.window().quick_look.as_ref().map(|look| &look.chat);
    col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .children(trouble_line(s, pane, look))
        .child(shown)
}

/// What stands in the rows' place, `notice`, over the message box `composer`
/// draws for the pane's sides and column. A first message needs the same
/// editor as every later one, at the same place in the tree as beside the
/// rows.
fn beside_box(
    notice: El,
    pane: u64,
    binding: &ChatBinding,
    s: &InWindow,
    composer: impl FnOnce(f32, f32) -> Option<El>,
) -> El {
    let width = crate::panes::room(pane).map_or(f32::MAX, |[width, _]| width);
    let side = if width < NARROW { 16. } else { 28. };
    let column = width.min(binding.chosen(s, s.id()).width.points());
    col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .child(notice)
        .children(composer(side, column))
}

/// The chat of `agent` in pane `pane`, at the level and width `binding`
/// keeps.
pub fn pane(s: &InWindow, pane: u64, agent: &Agent, binding: &ChatBinding) -> El {
    // Keep the viewport and editor in the same place in Rune's tree when
    // the explanation appears or is dismissed.
    col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .children(notice_line(s, pane, agent))
        .children(trouble_line(s, pane, s.chat_look(&agent.id)))
        .child(conversation(s, pane, agent, binding))
}

fn notice_line(s: &InWindow, pane: u64, agent: &Agent) -> Option<El> {
    let (note, key) = s.window().going.note(&agent.id)?;
    let key = key.to_owned();
    let line = row()
        .key(format!("chat-notice-line-{pane}"))
        .w_full()
        .center_y()
        .gap(S8)
        .px(S12)
        .py(S4)
        .fill(s.palette.sheet_2)
        .child(
            text(note)
                .font(scale::BODY)
                .color(s.palette.ink)
                .key("chat-notice-note")
                .grow(1.)
                .min_w(0.)
                .wrap_anywhere(),
        )
        .child(
            crate::ui::action::compact(s, "Dismiss", None, true, move |s, tx| {
                super::going::dismiss(s, tx, &key)
            })
            .key(format!("chat-notice-dismiss-{pane}")),
        );
    Some(line)
}

/// Why nothing new comes to a chat whose rows are there from before.
fn trouble_line(s: &InWindow, pane: u64, look: Option<&ChatLook>) -> Option<El> {
    let why = look?.trouble.as_deref()?;
    let line = row()
        .key(format!("chat-trouble-{pane}"))
        .w_full()
        .center_y()
        .px(S12)
        .py(S4)
        .fill(s.palette.sheet_2)
        .child(
            text(why)
                .font(scale::BODY)
                .color(s.palette.ink)
                .grow(1.)
                .min_w(0.)
                .wrap_anywhere(),
        );
    Some(line)
}

fn conversation(s: &InWindow, pane: u64, agent: &Agent, binding: &ChatBinding) -> El {
    let subject = Subject::Alfonso(agent.id.clone());
    let look = s.chat_look(&agent.id);
    let refused = look.filter(|look| look.not_readable);
    let notice = if refused.is_none()
        && let Some(start) = s.data.chat_start(&agent.id)
    {
        if let Some(chat) = reader(s, pane, subject) {
            return chat;
        }
        col()
            .w_full()
            .grow(1.)
            .min_h(0.)
            .center()
            .px(scale::HISTORY_INSET)
            .child(start_notice(s, pane, agent, start, false))
    } else if let Some(look) = refused {
        let words = look.notice.as_deref().unwrap_or(NotReadable::WORDS);
        let notice = crate::panes::notice(s, pane, crate::views::Component::Chat, words).body;
        // A chat that no app may read shows what the person sent it, and nothing
        // else is held of it.
        if let Some(sent) = reader(s, pane, subject.clone()) {
            return col().w_full().grow(1.).min_h(0.).child(notice).child(sent);
        }
        col().w_full().grow(1.).min_h(0.).child(notice)
    } else if look.is_some_and(|look| look.loading_history) {
        // A partly indexed page can contain real messages from months
        // ago. It must not look like the end of the conversation.
        col()
            .w_full()
            .grow(1.)
            .min_h(0.)
            .center()
            .px(scale::HISTORY_INSET)
            .gap(S6)
            .child(
                text("Loading chat history…")
                    .font(scale::HISTORY_TITLE)
                    .color(s.palette.ink),
            )
            .child(
                text("The latest messages will appear here when loading finishes.")
                    .font(scale::HISTORY_NOTE)
                    .min_w(0.)
                    .wrap_anywhere()
                    .color(s.palette.ink_2),
            )
    } else if let Some(chat) = reader(s, pane, subject) {
        return chat;
    } else {
        nothing_yet(s, agent)
    };
    beside_box(notice, pane, binding, s, |side, column| {
        composer(
            s,
            pane,
            agent,
            side,
            column,
            super::approval::header(s, pane, &agent.id),
        )
    })
}

fn start_notice(s: &InWindow, pane: u64, agent: &Agent, start: &StartStatus, compact: bool) -> El {
    let p = &s.palette;
    let failed = chat_start::failed(start);
    let align = |line: El| {
        if compact {
            line
        } else {
            line.w_full().align(Align::Center)
        }
    };
    let heading = align(
        text(chat_start::title(start, &agent.name))
            .font(if compact {
                scale::BODY
            } else {
                scale::HISTORY_TITLE
            })
            .color(if failed { p.ink } else { p.ink_2 })
            .min_w(0.)
            .wrap_anywhere(),
    );
    let body = chat_start::explanation(start).map(|words| {
        align(
            text(words)
                .font(scale::HISTORY_NOTE)
                .color(p.ink_2)
                .min_w(0.)
                .wrap_anywhere(),
        )
    });
    let retire = chat_start::can_retire(start).then(|| {
        let id = agent.id.clone();
        crate::ui::action::compact(s, chat_start::RETIRE, None, true, move |s, tx| {
            if s.data.chat_start(&id).is_some_and(chat_start::can_retire) {
                crate::dialog::details::open_agent_retirement(s, &id, tx);
            }
        })
        .key(format!("chat-start-retire-{pane}"))
    });
    // Only a card that waits in Approvals here can be opened.
    let waits = chat_start::card(start).filter(|id| s.model.asks.iter().any(|ask| ask.id == *id));
    let open_card = waits.map(|_| {
        let id = agent.id.clone();
        crate::ui::action::compact(s, chat_start::OPEN_CARD, None, true, move |s, tx| {
            // The card can have been answered since this was drawn, and
            // another one can be waiting.
            let card = s.data.chat_start(&id).and_then(chat_start::card);
            if let Some(card) = card.map(str::to_owned) {
                let press = crate::dialog::one_holder::By::Press(tx);
                crate::panes::ask_dialog::open(s, press, &card);
            }
        })
        .key(format!("chat-start-card-{pane}"))
    });
    let words = col()
        .min_w(0.)
        .shrink()
        .gap(S4)
        .child(heading)
        .children(body);
    let notice = if compact {
        row()
            .w_full()
            .min_w(0.)
            .center_y()
            .gap(S8)
            .px(S12)
            .py(S6)
            .fill(p.sheet_2)
            .child(words.grow(1.))
            .children(open_card)
            .children(retire)
    } else {
        col()
            .w_full()
            .max_w(scale::CHAT_NOTICE_WIDTH)
            .min_w(0.)
            .gap(S10)
            .items_center()
            .child(words.items_center())
            .children(open_card)
            .children(retire)
    };
    notice.key(format!("chat-start-notice-{pane}"))
}

/// The visible rows and, for a chat that has one, the box the person writes
/// in. Returns nothing until the chat has something to show.
pub fn reader(s: &InWindow, pane: u64, subject: Subject) -> Option<El> {
    marked_reader(s, pane, subject, None)
}

/// A line drawn over one row of a read-only chat: the row's key and the
/// line's words. A run's transcript opened from Analytics' Runs marks where
/// the selected run starts with one.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Marked {
    pub row: String,
    pub words: String,
}

/// [`reader`], with the line `marked` over its row.
pub(crate) fn marked_reader(
    s: &InWindow,
    pane: u64,
    subject: Subject,
    marked: Option<Marked>,
) -> Option<El> {
    let chat = s.chat_of(s.id(), pane, &subject).filter(|chat| chat.any)?;
    // How wide the pane was last drawn. Rune runs the view again when that
    // changes; before the pane's first frame there is no figure, and the
    // chat is laid out for a pane with room.
    let pane_width = match &subject {
        Subject::Step { .. } => rune::memo::layout_size(crate::panes::run_chart::SIDE),
        _ => crate::panes::room(pane),
    }
    .map(|size| size[0]);
    let narrow = pane_width.is_some_and(|width| width < NARROW);
    let side = if narrow { 16. } else { 28. };
    // The chat's column: as wide as the pane up to the width picked, with
    // the same room at both sides.
    let column = pane_width.unwrap_or(f32::MAX).min(chat.width.points());
    s.chat_files.pane_built(pane, subject.key(), &chat.list);
    let author = subject.alfonso(s);
    let approval = author.and_then(|agent| super::approval::header(s, pane, &agent.id));
    let viewport = if subject.read_only() {
        reader_viewport(s, pane, &subject, narrow, column, marked)
    } else {
        // The message box makes the enclosing pane ineligible for row reuse.
        // The scroll viewport gives the list a region that contains no editor.
        // Name it as the scrollbar wrapper does, so the element path stays put.
        #[cfg(test)]
        let depth = crate::screen_tests::kept_rows::List::read_depth();
        rune::memo::region_with(
            format!("{}-scroll-area", subject.viewport(pane)),
            // Opening or closing the header changes how many rows fit above
            // the editor. A countdown or a new title uses the same height.
            // Every page keeps its own reader of the chat, and the same pane of
            // a copied page otherwise goes on with the rows of the first.
            (
                s.pane_chat_key(s.id(), pane),
                subject.key(),
                narrow,
                column.to_bits(),
                approval.is_some(),
            ),
            || {
                #[cfg(test)]
                crate::screen_tests::kept_rows::List::Chat.region_built(depth);
                reader_viewport(s, pane, &subject, narrow, column, None)
            },
        )
    };
    let viewport = if subject.read_only() {
        viewport
    } else {
        let scope = subject.viewport(pane);
        let end = s.window().chat_ring_positions.at_end(&scope);
        let newest = (end.offered() || chat.goes_on_below()).then(|| {
            let subject = subject.key().to_owned();
            newest::draw(
                &s.palette,
                format!("chat-newest-{pane}"),
                scope.clone(),
                (Conversation::Chat, 0.),
                move |s, tx| {
                    super::going::scrolled(s, tx.window_key(), pane);
                    s.go_to_chat_end(tx, pane, &subject, &scope);
                },
            )
        });
        // The scroll region keeps its rows when the overlay alone changes.
        col()
            .w_full()
            .grow(1.)
            .shrink()
            .min_h(0.)
            .child(viewport)
            .children(newest)
    };
    let prompt = match (author, &subject) {
        (Some(agent), _) => composer(s, pane, agent, side, column, approval),
        (None, Subject::Quick(_)) => {
            super::quick::composer(s, pane, side, column, &Tones::of(&s.palette))
        }
        _ => None,
    };
    let start = author.filter(|_| !subject.read_only()).map(|agent| {
        // Keep the message box in the same slot when the watch clears the notice.
        col().key("chat-start-slot").w_full().min_w(0.).children(
            s.data
                .chat_start(&agent.id)
                .map(|start| start_notice(s, pane, agent, start, true)),
        )
    });
    Some(
        col()
            .w_full()
            .grow(1.)
            .min_h(0.)
            .child(viewport)
            .children(start)
            .children(prompt),
    )
}

/// What a Fonso's message box is measured by, with its notes over and under it.
pub(crate) const MEASURED_BOX: &str = "chat-box-measured";

fn composer(
    s: &InWindow,
    pane: u64,
    agent: &Agent,
    side: f32,
    column: f32,
    approval: Option<El>,
) -> Option<El> {
    let tones = Tones::of(&s.palette);
    let below = |inside: El| {
        let column = col().w_full().max_w(column).px(side).child(inside);
        row().w_full().justify_center().pb(S12).child(column)
    };
    if let Some(away) = s.data.moved_away(&agent.id) {
        let own = s.window().boxes.chat(&agent.id);
        let least = own.and_then(|own| own.height.get());
        let notice = super::moved_away::notice(s, pane, agent, away, least, &tones);
        return Some(below(notice));
    }
    let composer = s.composer(&agent.id)?;
    // The window's poll makes its editors before it draws; until then the
    // box shows the shared words, as editors made from them would.
    let made;
    let own = match s.window().boxes.chat(&agent.id) {
        Some(own) => {
            own.editor.drew();
            own
        }
        None => {
            made = crate::state::window::boxes::ChatBox::new(
                &composer.draft,
                crate::shown::ShownBy::peek(&s.model),
            );
            &made
        }
    };
    let (window, id) = (s.id(), agent.id.clone());
    // How high the box is, for the notice that takes its place when the Fonso
    // moves out of reach. No draw reads it before that.
    let prompt = alfonso_prompt(s, pane, agent, (composer, own), &tones, approval)
        .key(MEASURED_BOX)
        .on_drawn_layout_tx(move |s: &mut App, [_, _, _, height], tx| {
            let window = s.windows.find(window);
            if let Some(own) = window.and_then(|window| window.boxes.chat(&id)) {
                own.height.set(Some(height));
            }
            tx.live_only();
        });
    Some(below(
        col()
            .w_full()
            // A move to another harness says how it goes just above
            // the box, where the chat's newest line is. Its slot is
            // always there, so the box keeps its place among the parts
            // whether or not the line shows.
            .child(
                col()
                    .key("chat-harness-move-slot")
                    .w_full()
                    .min_w(0.)
                    .children(super::moving::line(s, agent, &tones)),
            )
            .child(prompt),
    ))
}

/// The name under which Rune keeps a built row between frames.
///
/// Rune looks a kept row up by this name alone, across the whole window:
/// neither the list it stands in nor the inputs passed beside the name are
/// part of it. Every chat ends in a row named `end`, and one chat can show
/// in two panes, so a row's own key is not enough. The second use of a name
/// in one build is built again each time and never kept.
///
/// The row's builder gives its root this same name as its key. Rune keys a
/// kept row's root with the name it is kept under, and its debug check
/// compares that with a fresh build, so the two must agree. The list then
/// sets the mounted row's key to the row's own, so a row is still found by
/// its own key.
pub(crate) fn row_memo_id(pane: u64, subject: &Subject, row: &str) -> String {
    format!("{}:{row}", subject.viewport(pane))
}

fn reader_viewport(
    s: &InWindow,
    pane: u64,
    subject: &Subject,
    narrow: bool,
    column: f32,
    marked: Option<Marked>,
) -> El {
    let window = s.id();
    let Some(chat) = s.chat_of(s.id(), pane, subject) else {
        return el();
    };
    if !subject.read_only() {
        chat.ring.remember_viewport(
            &s.windows.get(window).chat_ring_positions,
            &subject.viewport(pane),
        );
    }
    let side = if narrow { 16. } else { 28. };
    let inside = column - 2. * side;
    let key_of = subject.clone();
    let row_of = subject.clone();
    let seen_of = subject.clone();
    let up_of = subject.clone();
    // The names of the rows are read again only when they or their order
    // changed: a change inside a row is none of that.
    let version = (chat.born, chat.list.order(), marked.clone());
    let list = col()
        .key(rows_key(pane))
        .w_full()
        // Rune builds rows on demand only in a column of this kind.
        .growth(GrowthSpec::default())
        .virtual_rows(
            chat.list.len(),
            ROW_GUESS,
            move |s: &App, at| {
                #[cfg(test)]
                checked::NAMES_READ.set(checked::NAMES_READ.get() + 1);
                let key = s
                    .chat_of(window, pane, &key_of)
                    .and_then(|chat| chat.list.get(at))
                    .map_or("", |held| &*held.name);
                Cow::Borrowed(key)
            },
            move |s: &App, at| {
                // Rune builds the rows in sight later, handing each the app.
                let s = &InWindow::new(s, window);
                let Some(chat) = s.chat_of(window, pane, &row_of) else {
                    return el();
                };
                let Some(one) = chat.list.get(at) else {
                    return el();
                };
                #[cfg(test)]
                chat.built_rows.set(chat.built_rows.get() + 1);
                #[cfg(test)]
                let depth = crate::screen_tests::kept_rows::List::read_depth();
                // The same row key can appear in several readers with different settings.
                let kept = row_memo_id(pane, &row_of, &one.name);
                // The page this pane's reader is kept under, looked up without
                // a read Rune records. Rune counts what a row reads as read by
                // the pane holding the list, and the window's copy of its page
                // changes whenever any pane on it changes its level or width:
                // reading that copy here built every chat pane on the page
                // again. The pane is built again anyway when the page changes,
                // since the page is among its own inputs (`holder::node`).
                let (page, _) = s.pane_chat_key(window, pane);
                let line = marked
                    .as_ref()
                    .filter(|marked| marked.row == *one.name)
                    .map(|marked| marked.words.clone());
                rune::memo::region_with(
                    kept.clone(),
                    (
                        page,
                        pane,
                        row_of.key(),
                        narrow,
                        column.to_bits(),
                        (chat.look, one.revision),
                        &line,
                    ),
                    || {
                        // Rune must not record this read: every change of the
                        // chat would then build every row again. So all that a
                        // row takes from the pane's chat has to be among the
                        // inputs above, or be read by a cell of its own: the
                        // row and what is beside it are in its revision, as is
                        // whether the person opened it; the settings and the
                        // titles of searches are in the look; the working
                        // line's words and the ring have cells.
                        let chat = s
                            .peek_chat(window, pane, &row_of)
                            .expect("row source has a chat");
                        let one = chat.list.get(at).expect("the row of the inputs");
                        let agent = row_of.alfonso(s);
                        let run = row_of.reader(s);
                        let name = match (agent, &run) {
                            (Some(agent), _) => agent.name.as_str(),
                            (_, Some(run)) => run.name.as_str(),
                            _ => match row_of.work_name(s).or_else(|| row_of.quick_name()) {
                                Some(name) => name,
                                None => return el(),
                            },
                        };
                        let c = Tones::of(&s.palette);
                        // A picture's row says it is in sight, and the poll
                        // reads the picture over the link of the row's own
                        // chat.
                        let pictures = super::files::row_pictures(
                            s,
                            agent.map(|agent| agent.id.as_str()),
                            &one.row,
                        );
                        if s.chat_files
                            .row_built(pane, row_of.key(), &one.row.key, pictures)
                            | s.chat_files.say_row_built(pane, row_of.key(), &one.row)
                        {
                            s.wake_for_poll();
                        }
                        let around = Around {
                            stream: &chat.stream,
                            s,
                            c: &c,
                            view: &chat.settings,
                            narrow,
                            width: inside,
                            key: row_of.key(),
                            pane,
                            name,
                            agent,
                            run_lead: run.as_ref().map(|run| &run.lead),
                            elapsed: &chat.elapsed,
                            doing: &chat.doing,
                            unfolded: &chat.unfolded,
                            said_toggles: &chat.said_toggles,
                            titles: &chat.titles,
                            ring: (!row_of.read_only()).then(|| {
                                chat.ring
                                    .row(&one.row, row_of.viewport(pane))
                                    .in_pane(s, pane)
                            }),
                        };
                        // The column stands in the pane's middle.
                        #[cfg(test)]
                        {
                            if crate::screen_tests::kept_rows::List::read_depth() > depth {
                                crate::screen_tests::kept_rows::List::Chat.built();
                                crate::screen_tests::chat_retry::built(matches!(
                                    item_of(one),
                                    Some(Item::Line(line)) if line.countdown
                                ));
                            }
                        }
                        let shown = |above: f32| {
                            row().w_full().justify_center().child(
                                el().w_full()
                                    .max_w(column)
                                    .px(side)
                                    .child(chat_row(&chat.list, at, above, &around, pane)),
                            )
                        };
                        // The line stands inside the row, so going to the
                        // row brings the line into sight with it. The room
                        // above the row goes above the line, which then
                        // stands close over what it marks.
                        match &line {
                            Some(words) => col()
                                .key(kept.clone())
                                .w_full()
                                .child(
                                    row().w_full().justify_center().child(
                                        el().w_full()
                                            .max_w(column)
                                            .px(side)
                                            .pt(rows::above(one.row.above))
                                            .pb(S8)
                                            .child(crate::panes::step_log::draw::run_divider(
                                                words.clone(),
                                                &s.palette,
                                            )),
                                    ),
                                )
                                .child(shown(0.)),
                            None => shown(rows::above(one.row.above)).key(kept.clone()),
                        }
                    },
                )
            },
        )
        .virtual_rows_version(version)
        // Build pictures before they scroll into sight so their bytes can
        // be requested while the reader is still a few rows away. Keep
        // the reach explicit: without it Rune builds at least 32 rows at
        // the end, even when the pane shows only a few.
        .virtual_overscan(0.5, 0.25)
        // Nothing the view draws depends on which rows are in sight, so
        // this asks for no second run of the view.
        .on_visible_rows(move |s: &mut App, visible| {
            s.chat_files.saw(pane, seen_of.key(), visible.clone());
            if s.windows.has(window) {
                s.chat_saw(window, pane, &seen_of, visible);
            }
            false
        });
    let viewport = col()
        .key(subject.viewport(pane))
        .role("list")
        .label(match (subject.alfonso(s), subject.quick_name()) {
            (Some(agent), _) => format!("Chat with {}", agent.name),
            (None, Some(_)) => "Chat".to_owned(),
            (None, None) => "Run transcript".to_owned(),
        })
        .w_full()
        .grow(1.)
        .shrink()
        .min_h(0.)
        // Opens at its end and stays there while rows are added, until the
        // person scrolls away. Where the chat goes on under the last row that
        // is no end: more of it comes in there, and the first row in sight
        // keeps its place.
        .scroll(match chat.goes_on_below() {
            true => ScrollSpec::default(),
            false => ScrollSpec::stick_bottom(),
        })
        // The wheel still scrolls the list; it is only heard here to know that
        // the person moves by hand.
        .on_wheel(move |s: &mut App, ev: WheelEvent, tx| {
            let by_hand = ev.dy != 0. && !ev.momentum && !up_of.read_only();
            if by_hand && s.windows.has(tx.window_key()) {
                super::going::scrolled(s, tx.window_key(), pane);
            }
            false
        })
        .child(list);
    // The window's root lands every change at once (`root` in `main.rs`),
    // which would also stop the glide the poll asked for.
    let glide = s.window().chat_gliding.get(&pane);
    let viewport = if glide.is_some_and(|glide| glide.turned == chat.turned) {
        viewport.animated_changes()
    } else {
        viewport
    };
    let scope = subject.viewport(pane);
    let at_end = (!subject.read_only()).then(|| s.window().chat_ring_positions.at_end(&scope));
    let viewport = if subject.read_only() {
        viewport
    } else {
        super::shortcuts::watch_selection(chat.ring.watch(viewport, &scope), pane)
    };
    let viewport = viewport
        .on_at_bottom_if(move |_: &mut App, at| {
            at_end.as_ref().is_some_and(|at_end| at_end.note(at))
        })
        .scroll_bar(&s.kit);
    if subject.read_only() {
        viewport
    } else {
        // Moving the scrollbar starts with a press on a sibling of the list.
        // Don't jump away once the person has started using the chat by hand.
        viewport.on_any_press(move |s: &mut App, _, p, tx| {
            if p.x >= 0. && p.x < p.w && p.y >= 0. && p.y < p.h && s.windows.has(tx.window_key()) {
                super::going::scrolled(s, tx.window_key(), pane);
            }
        })
    }
}

/// Moves through the read-only chat. At Everything there are no folds to
/// open, and writing keys remain with the controls that can write.
pub fn read_key(s: &mut App, pane: u64, subject: &Subject, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.mods != Mods::default() {
        return false;
    }
    if s.chat_of(tx.window_key(), pane, subject).is_none() {
        return false;
    }
    let key = subject.viewport(pane);
    // A line key moves by a distance from where the reader is, never to an
    // offset: see `key` below.
    match &ev.key {
        Key::Up => tx.scroll_by(key, 0., -CHAT_SCROLL_STEP),
        Key::Down => tx.scroll_by(key, 0., CHAT_SCROLL_STEP),
        Key::Text(letter) if letter == "k" => tx.scroll_by(key, 0., -CHAT_SCROLL_STEP),
        Key::Text(letter) if letter == "j" => tx.scroll_by(key, 0., CHAT_SCROLL_STEP),
        Key::PageUp => tx.scroll_page(key, -1),
        Key::PageDown => tx.scroll_page(key, 1),
        Key::Text(letter) if letter == " " => tx.scroll_page(key, 1),
        Key::Home => tx.scroll_to_y(key, 0.),
        Key::End => s.go_to_chat_end(tx, pane, subject.key(), &key),
        _ => return false,
    }
    if !subject.read_only() {
        super::going::scrolled(s, tx.window_key(), pane);
    }
    true
}

/// What a chat pane says while it has nothing of its Alfonso's chat to
/// show, and why.
fn nothing_yet(s: &App, agent: &Agent) -> El {
    let why = s
        .chat_look(&agent.id)
        .and_then(|look| look.notice.clone())
        .unwrap_or_else(|| "Reading the chat…".into());
    says(s, why)
}

/// `why`, in the middle of a chat that has no rows.
pub(super) fn says(s: &App, why: String) -> El {
    col().w_full().grow(1.).min_h(0.).center().child(
        text(why)
            .font(TextStyle::new(12., 400.))
            .min_w(0.)
            .wrap_anywhere()
            .color(s.palette.ink_3),
    )
}

pub(crate) fn call_doctor(
    s: &mut App,
    pane: u64,
    agent: &str,
    sent: &alfonso_core::wire::outbox::Sent,
    tx: &mut Tx,
) {
    use alfonso_core::panes::doctor::CalledFrom;

    if sent.agent != agent || !alfonso_core::wire::outbox::offers_doctor(&sent.state) {
        return;
    }
    let Some(alfonso) = s.agent(agent).map(|agent| agent.name.clone()) else {
        return;
    };
    let context = sent.refusal().map(|refusal| refusal.context());
    // The refusal can be days old, so a refusal from before today names
    // its day.
    let now = s.fleet_model().now;
    let at = context
        .and_then(|context| i64::try_from(context.at_ms).ok())
        .map(|at| alfonso_core::model::written_at(at, now, s.zone()))
        .filter(|words| !words.is_empty());
    s.press_doctor(
        CalledFrom::RefusedMessage { alfonso, at },
        context,
        Some(crate::dialog::doctor::ReturnTo::Chat {
            pane,
            agent: agent.into(),
            message: sent.id.clone(),
        }),
        tx,
    );
}

pub(crate) fn return_from_doctor(s: &mut App, pane: u64, agent: &str, message: &str, tx: &mut Tx) {
    use super::going::{Request, Ring, Stand, Target};

    let still_refused =
        s.data.outbox.for_agent(agent).any(|sent| {
            sent.id == message && alfonso_core::wire::outbox::offers_doctor(&sent.state)
        });
    // A row of a list is named after the message's entry.
    let row = match s.data.chat_of(agent) {
        Some(_) => alfonso_chat::list::thing::key(message, Kind::Person),
        None => message.to_owned(),
    };
    let to_call = Request {
        window: s.windows.id_of(tx.window_key()),
        pane,
        subject: Subject::Alfonso(agent.to_owned()),
        target: Target::Stop(super::ring::status_id(&row, Does::CallDoctor)),
        stand: Stand::InSight,
        ring: Ring::Moves,
    };
    if still_refused && super::going::go(s, to_call, tx) {
        crate::ui::focus_when_shown(tx, crate::holder::pane_key(pane));
    } else {
        s.pick_chat_ring(tx.window_key(), pane, agent, None);
        crate::ui::focus_when_shown(tx, super::moved_away::keyboard_key(s, pane, agent));
    }
}

/// Keys for the chat list, not for the message field or a focused control.
pub(crate) fn key<'a>(
    s: &mut App,
    pane: u64,
    chat: impl Into<ChatRef<'a>>,
    ev: &KeyEvent,
    tx: &mut Tx,
) -> bool {
    use alfonso_core::panes::chat_ring::{Key as R, Scroll};

    let chat = chat.into();

    if tx.focused() != Some(crate::holder::pane_key(pane).as_str()) {
        return false;
    }
    if attachment_key(s, chat, ev, tx) {
        return true;
    }
    // Layout mode and pane letters are the page's, and wait while a quick
    // session covers it.
    if (matches!(chat, ChatRef::Agent(_))
        && (s.windows.get(tx.window_key()).layout.on
            || *s.windows.get(tx.window_key()).pane_letters))
        || s.windows.get(tx.window_key()).dialog.is_some()
        || s.windows.get(tx.window_key()).menu.is_some()
    {
        return false;
    }
    let repeat = tx.key_repeat();
    let key = if matches!(ev.key, Key::Command('c' | 'C')) && !ev.mods.shift && !ev.mods.alt {
        R::Copy {
            selected: crate::menu::selection(tx).is_some(),
        }
    } else {
        if ev.mods != Mods::default() {
            return false;
        }
        match &ev.key {
            Key::Up => R::Up,
            Key::Down => R::Down,
            Key::Left => R::Left,
            Key::Right => R::Right,
            Key::Enter => R::Enter {
                repeat,
                stop_offered: stop_offered(s, tx.window_key(), chat),
            },
            Key::Escape => R::Escape,
            Key::PageUp => R::Scroll(Scroll::PageUp),
            Key::PageDown => R::Scroll(Scroll::PageDown),
            Key::Home => R::Scroll(Scroll::Home),
            Key::End => R::Scroll(Scroll::End),
            Key::Text(letter) => match letter.as_str() {
                "1" => R::Level(Level::Conversation),
                "2" => R::Level(Level::Activity),
                "3" => R::Level(Level::Work),
                "4" => R::Level(Level::Everything),
                "q" => R::Quote,
                "s" => R::SendNow,
                "d" => R::Settings,
                "m" => R::Model,
                // A call's card opens on Space as on Return.
                " " if on_call_card(s, tx.window_key(), pane, chat) => R::Enter {
                    repeat,
                    stop_offered: false,
                },
                _ => return false,
            },
            _ => return false,
        }
    };
    press(s, pane, chat, key, ev, tx)
}

/// Whether the ring is on the card of a voice call.
fn on_call_card(s: &App, which: impl Which, pane: u64, chat: ChatRef) -> bool {
    use alfonso_core::panes::chat_ring::Kind;
    let chat = s.chat_of(which, pane, &chat.subject());
    let picked = chat.and_then(|chat| chat.ring.picked_stop());
    picked.is_some_and(|picked| picked.kind == Kind::VoiceCall)
}

/// Carries out one of the chat's keys on its ring, from the key itself in
/// the chat or from its shortcut-key chord in the chat or its message box.
/// `ev` is the key as it arrived, which a scroll passes on to the list.
pub(super) fn press(
    s: &mut App,
    pane: u64,
    of: ChatRef,
    key: alfonso_core::panes::chat_ring::Key,
    ev: &KeyEvent,
    tx: &mut Tx,
) -> bool {
    use alfonso_core::panes::chat_ring::{self, Action, Key as R};

    let repeat = tx.key_repeat();
    let subject = of.subject();
    // What the window keeps of the chat is kept by its subject's key: an
    // Alfonso's id, or a quick session's own.
    let kept = subject.key();
    let chat = s.chat_of(tx.window_key(), pane, &subject);
    let old = chat.and_then(PaneChat::ringed);
    if key == R::Escape && old.is_none() {
        return false;
    }
    let viewport = subject.viewport(pane);
    let up = key == R::Up;
    if let Some(chat) = chat {
        chat.ring.remember_viewport(
            &s.windows.get(tx.window_key()).chat_ring_positions,
            &viewport,
        );
    }
    let step = chat_ring::step(
        chat.map_or(&[], |chat| chat.stops().rules.as_slice()),
        old.map(str::to_owned).as_ref(),
        |id| chat.is_some_and(|chat| chat.stop_in_sight(id, &viewport)),
        key,
    );
    let moved = old != step.ring.as_deref();
    let time = step
        .ring
        .as_deref()
        .and_then(|id| chat?.stops().target(id))
        .filter(|target| {
            matches!(target.press, super::ring::Press::Arrival(_)) && matches!(key, R::Up | R::Down)
        })
        .map(|_| pane);
    let hint = &mut s.windows.get_mut(tx.window_key()).chat_time_by_key;
    if **hint != time {
        **hint = time;
    }
    if moved {
        s.release_chat_stop(pane, tx);
        s.pick_chat_ring(tx.window_key(), pane, kept, step.ring.clone());
    }
    match step.action {
        // Up with no stop above the ring to move to: the person is trying
        // to go further up.
        Action::None if up => {
            super::going::scrolled(s, tx.window_key(), pane);
        }
        Action::None => {}
        Action::Reveal => {
            if matches!(key, R::Up | R::Down) {
                super::going::scrolled(s, tx.window_key(), pane);
            }
            if let Some((chat, id)) = s
                .chat_of(tx.window_key(), pane, &subject)
                .zip(step.ring.as_deref())
            {
                chat.ring.remember_viewport(
                    &s.windows.get(tx.window_key()).chat_ring_positions,
                    &viewport,
                );
                chat.reveal_stop(id, viewport, tx);
            }
        }
        Action::Press if !repeat => {
            let press = s
                .chat_of(tx.window_key(), pane, &subject)
                .zip(step.ring.as_deref())
                .and_then(|(chat, id)| {
                    let target = chat.stops().target(id)?;
                    super::ring::activation(
                        s,
                        tx.window_key(),
                        pane,
                        kept,
                        &chat.list.get(target.row)?.row,
                        id,
                        target,
                    )
                });
            if let Some(press) = press {
                press(s, tx);
            }
        }
        Action::Press => {}
        Action::StartStopHold => match of {
            ChatRef::Agent(agent) => s.stop_key_down(pane, agent, tx),
            ChatRef::Quick(_) => super::quick::hold_from_ring(s, pane, tx),
        },
        Action::Write => {
            let box_there = match of {
                ChatRef::Agent(agent) => s.composer(agent).is_some(),
                ChatRef::Quick(_) => true,
            };
            if !repeat && box_there {
                let key = match of {
                    ChatRef::Agent(agent) => super::moved_away::keyboard_key(s, pane, agent),
                    ChatRef::Quick(_) => super::composer::chat_words_key(pane, of),
                };
                crate::ui::focus(tx, key);
            }
        }
        Action::QuoteSelection => return super::composer::quote(s, pane, of, None, tx),
        Action::CopySelection => return false,
        Action::QuoteMessage | Action::CopyMessage => {
            let words = s
                .chat_of(tx.window_key(), pane, &subject)
                .zip(step.ring.as_deref())
                .and_then(|(chat, id)| {
                    let held = chat.list.get(chat.stops().target(id)?.row)?;
                    if held.row.stopped && step.action == Action::QuoteMessage {
                        return None;
                    }
                    match item_of(held)? {
                        Item::Said(said) | Item::Reply(said) => Some(said.quote_text()),
                        Item::User(user) => Some(user.text.clone()),
                        _ => None,
                    }
                });
            if let Some(words) = words {
                if step.action == Action::QuoteMessage {
                    return super::composer::quote(s, pane, of, Some(&words), tx);
                }
                crate::panes::document::copy_text(s, words, tx);
            }
        }
        Action::Settings => {
            let window = s.windows.id_of(tx.window_key());
            if let Some(binding) = binding_of(s, window, pane, of) {
                super::detail::open(s, pane, binding, tx);
            }
        }
        Action::Model => match of {
            ChatRef::Agent(agent) => {
                if model_picker(s, tx.window_key(), pane, agent) {
                    crate::dialog::model::open(s, agent, tx);
                }
            }
            ChatRef::Quick(_) => super::quick::open_model(s, tx),
        },
        Action::SendNow => {
            if repeat {
                return true;
            }
            let agent = subject.key();
            let Some(id) = s
                .chat_reader(tx.window_key(), pane, agent)
                .and_then(|chat| chat.sendable_now())
                .map(str::to_owned)
            else {
                return false;
            };
            let does = Does::SendNow;
            let control = super::ring::status_id(&id, does);
            s.sent_act(
                pane,
                agent,
                &id,
                (does, s.person_sleeping(agent), &s.data.chat_at(agent)),
                &control,
                tx,
            );
        }
        Action::Level(level) => {
            let window = s.windows.id_of(tx.window_key());
            if let Some(binding) = binding_of(s, window, pane, of) {
                binding.set_level(s, window, Some(level));
            }
        }
        Action::Scroll(_) => return read_key(s, pane, &subject, ev, tx),
    }
    true
}

/// The binding of the Chat pane `pane` of the window `window`, which shows
/// `chat`.
fn binding_of(s: &App, window: WindowId, pane: u64, chat: ChatRef) -> Option<ChatBinding> {
    match chat {
        ChatRef::Agent(agent) => Some(super::binding::of(window, pane, agent)),
        ChatRef::Quick(_) => super::quick::binding_in(s, window, pane),
    }
}

/// Opens the attachment picker from the pane or its message field, on the keys
/// that the paperclip's tooltip names.
pub(super) fn attachment_key(s: &mut App, chat: ChatRef, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // Control on macOS and the Windows or Super key elsewhere make other
    // chords.
    let other = if cfg!(target_os = "macos") {
        ev.mods.ctrl
    } else {
        ev.mods.logo
    };
    if ev.mods.cmd
        && ev.mods.shift
        && !ev.mods.alt
        && !other
        && matches!(ev.key, Key::Command('a' | 'A'))
    {
        if !tx.key_repeat() {
            match chat {
                ChatRef::Agent(_) if !super::composer::takes_words(s, chat) => {}
                ChatRef::Agent(agent) => super::files::pick(s, agent, tx),
                ChatRef::Quick(_) => super::quick::attach(s, tx),
            }
        }
        return true;
    }
    false
}

pub(crate) fn release_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    ev.key == Key::Enter && (s.release_stop_key(tx) || s.release_interrupt_key(tx))
        || crate::source::quick_sessions::chats::stop::release_key(s, ev, tx)
}

pub(crate) fn hints<'a>(
    s: &App,
    which: impl Which,
    pane: u64,
    chat: impl Into<ChatRef<'a>>,
) -> Vec<alfonso_core::pane_keys::Hint> {
    let chat = chat.into();
    let kind = s
        .chat_reader(which, pane, chat.subject().key())
        .and_then(PaneChat::ringed_kind);
    let offered = matches!(kind, Some(alfonso_core::panes::chat_ring::Kind::Working))
        && stop_offered(s, which, chat);
    let model = match chat {
        ChatRef::Agent(agent) => model_picker(s, which, pane, agent),
        ChatRef::Quick(_) => super::quick::changes_model(s, which),
    };
    let mut hints = alfonso_core::panes::chat_ring::hints(kind, model, offered);
    // A quick session that is gone takes no more words, and neither does a
    // Fonso that can't be reached. A quick session's messages wait nowhere to
    // be sent sooner.
    let writes = super::composer::takes_words(s, chat);
    let waits = matches!(chat, ChatRef::Agent(_));
    hints.retain(|(key, says)| {
        (waits || *key != "s") && (writes || (*key != "q" && *says != "Write"))
    });
    hints
}

fn stop_offered(s: &App, which: impl Which, chat: ChatRef) -> bool {
    let agent = match chat {
        ChatRef::Agent(agent) => agent,
        ChatRef::Quick(_) => {
            return s
                .windows
                .get(which)
                .quick_look
                .as_ref()
                .and_then(|look| look.chat.stop.control)
                .is_some_and(StopControl::accepts_press);
        }
    };
    !s.data.out_of_hand(agent)
        && s.composer(agent).is_some()
        && s.chat_look(agent)
            .and_then(|look| look.stop.control)
            .is_some_and(|control| control.accepts_press())
}

/// The key of the whole box the person writes in, including quotes and files.
pub fn prompt_key(pane: u64) -> String {
    format!("prompt-{pane}")
}

/// What a press on one of the message box's own controls does.
pub(super) type Act = Rc<dyn Fn(&mut App, &mut Tx)>;

/// What a drag begun on Stop does as it goes, a key pressed on it, a file
/// carried over the box, and files dropped on it.
pub(super) type DragAct = Rc<dyn Fn(&mut App, &rune::Drag, &mut Tx)>;
pub(super) type KeyAct = Rc<dyn Fn(&mut App, &KeyEvent, &mut Tx) -> bool>;
pub(super) type HoverAct = Box<dyn Fn(&mut App, bool, &mut Tx)>;
pub(super) type DropAct = Box<dyn Fn(&mut App, &[std::path::PathBuf], &mut Tx)>;

/// A press that sends what the box holds, and a name for exactly what it
/// would send and where. The button stands in the window under that name, so
/// a click begun on the button of one message never ends on that of another.
pub(super) type Sends = (String, Act);

/// What a hold on Stop does.
pub(super) struct StopHold {
    pub drag: DragAct,
    /// Its own keys, where the button takes the keyboard. An Alfonso's
    /// doesn't: Return held on the chat's Working line stops it.
    pub keyboard: Option<KeyAct>,
}

/// What the message box draws, and what its controls do, whoever's chat it
/// writes to. What a chat doesn't offer is not here, and is left out.
pub(super) struct MessageBox<'a> {
    pub chat: ChatRef<'a>,
    /// Where the box was drawn to send, which a press must still find.
    pub shown: Drawn,
    pub draft: &'a crate::quote_box::Draft,
    /// Whether the box holds something to send.
    pub drafted: bool,
    /// Whether a file of the message isn't ready, so that Send waits for it.
    pub waits_for_file: bool,
    /// Whether a file is being dragged over the box.
    pub file_over: bool,
    pub look: &'a ChatLook,
    /// Whether the chat is read from a computer that can't be written to
    /// now, which leaves out the controls that act there.
    pub away: bool,
    /// What the empty field says, and what a screen reader calls it.
    pub field: String,
    pub spoken: String,
    /// Said over the box while a message would wake the Alfonso.
    pub wake_note: Option<String>,
    pub tray: Option<El>,
    /// What stands under the words after the way to add files: the model,
    /// and for an Alfonso what else bears on its next message.
    pub under: Vec<El>,
    pub spot: crate::voice::Spot,
    /// Whether the box may start a voice message.
    pub voice: bool,
    /// The key Send is drawn under, the press that sends, and the one that
    /// sends after the running turn.
    pub send_key: &'static str,
    pub send: Sends,
    pub send_after: Option<Sends>,
    /// The key Stop is drawn under, and what a hold on it does. The hold is
    /// worked out only where Stop can be held: it reads the chat's
    /// transcript, and a pane that reads it is built again for every change
    /// of any transcript.
    pub stop_key: &'static str,
    pub stop: Box<dyn Fn() -> StopHold + 'a>,
    pub attach: Act,
    pub file_hover: HoverAct,
    pub file_drop: DropAct,
    /// Lines under the box, by their keys: why a file was left out, or how
    /// the last message or stop ended.
    pub notes: Vec<(&'static str, String, Color)>,
}

impl MessageBox<'_> {
    /// Where the box offers names and commands: only an Alfonso's does.
    fn mentions(&self, pane: u64) -> Option<crate::composer_mentions::BoxAt> {
        match self.chat {
            ChatRef::Agent(agent) => Some(crate::composer_mentions::BoxAt::Chat {
                pane,
                agent: agent.to_owned(),
            }),
            ChatRef::Quick(_) => None,
        }
    }
}

/// [`prompt`] over an Alfonso's chat. `chat` is the shared draft and `own`
/// this window's editors over it.
fn alfonso_prompt(
    s: &InWindow,
    pane: u64,
    agent: &Agent,
    (chat, own): (&Composer, &crate::state::window::boxes::ChatBox),
    c: &Tones,
    approval: Option<El>,
) -> El {
    let window = s.id();
    let (drop, hover, picker) = (agent.id.clone(), agent.id.clone(), agent.id.clone());
    let wake_shown = s.person_sleeping(&agent.id);
    let wake_note = wake_shown.then(|| wake_note(&agent.name));
    let field = format!("Message {}", agent.name);
    let spoken = wake_note
        .as_ref()
        .map_or_else(|| field.clone(), |note| format!("{field}. {note}"));
    let nothing = ChatLook::default();
    let look = s.chat_look(&agent.id).unwrap_or(&nothing);
    let fallback = super::fallback::shown(s, agent);
    let speed = match &fallback {
        // The line then names the model that answers instead, and the chat's
        // own model's speed would read as that one's.
        Some(_) => None,
        None => {
            let (hosted, reader) = s.data.chat_model_inputs(&agent.id);
            let place = crate::source::stats_reads::chat_place(&s.data, &agent.id);
            super::speed::beside(s, pane, place, (hosted, reader.as_ref()), c)
        }
    };
    let under = model(s, pane, agent, fallback.as_ref(), c)
        .into_iter()
        .chain(speed)
        .chain(
            fallback
                .as_ref()
                .and_then(|fallback| super::fallback::card(s, pane, agent, fallback)),
        )
        .chain(plan_mark(s, agent, c))
        .chain(summarizer_line(s, agent, c))
        .collect();
    let at = crate::composer_mentions::BoxAt::Chat {
        pane,
        agent: agent.id.clone(),
    };
    let drawn = DrawnSend::of(s, &agent.id, wake_shown);
    let place = if look.steers { "send-steers" } else { "send" };
    let sends = |place: &str, control: &'static str, steer: bool| -> Sends {
        (
            drawn.key(place, pane, &agent.id),
            Rc::new(send_from_button(
                at.clone(),
                agent.id.clone(),
                pane,
                control,
                steer,
                drawn.clone(),
            )),
        )
    };
    let notes = chat
        .files
        .note
        .iter()
        .map(|note| ("chat-file-note", note.clone(), c.danger))
        .chain(look.stop.failed.iter().map(|reason| {
            (
                "stop-failed",
                reason.clone(),
                s.palette.write_failure(reason),
            )
        }))
        .chain(
            (s.data.says_no_link(&agent.id))
                .then(|| away_line(s, agent))
                .flatten()
                .map(|line| ("away-line", line, c.ink_3)),
        )
        .collect();
    prompt(
        s,
        pane,
        MessageBox {
            chat: ChatRef::Agent(&agent.id),
            shown: Drawn::Agent(wake_shown, s.data.chat_at(&agent.id)),
            draft: &own.editor.draft,
            drafted: chat.has_message(),
            waits_for_file: chat.files.preparing() > 0,
            file_over: own.file_over == Some(pane),
            look,
            away: s.data.says_no_link(&agent.id),
            field,
            spoken,
            wake_note,
            tray: super::files::tray(
                s,
                ChatRef::Agent(&agent.id),
                &chat.files.staged,
                chat.files.waiting(),
            ),
            under,
            spot: super::shortcuts::voice_spot(window, pane, ChatRef::Agent(&agent.id)),
            voice: true,
            send_key: "send",
            send: sends(place, "send", true),
            send_after: Some(sends("send-after-turn", "send-after-turn", false)),
            stop_key: "stop",
            stop: Box::new(|| stop_hold(s, &agent.id)),
            attach: Rc::new(move |s, tx| super::files::pick(s, &picker, tx)),
            file_hover: Box::new(move |s, over, _| {
                if let Some(chat) = s.chat_box_mut(window, &hover) {
                    if over {
                        chat.file_over = Some(pane);
                    } else if chat.file_over == Some(pane) {
                        chat.file_over = None;
                    }
                }
            }),
            file_drop: Box::new(move |s, paths, _| super::files::drop(s, &drop, paths)),
            notes,
        },
        c,
        approval,
    )
}

/// The box the person writes in. Their words follow any approval. A row under them
/// holds everything else about a message: a way to add files, the model
/// that answers, how much of the Alfonso's work the chat shows, and the way
/// to send.
pub(super) fn prompt(
    s: &InWindow,
    pane: u64,
    of: MessageBox,
    c: &Tones,
    approval: Option<El>,
) -> El {
    use crate::composer_mentions as mentions;

    let at = of.mentions(pane);
    let quotes_of = of.chat.owned();
    // The kit sets its own message field type, 13 points on a 17.5 point line.
    let after = &of.draft.after;
    // The box grows upward to half its pane before its words scroll.
    let grows_to =
        alfonso_core::panes::message_box::grows_to(crate::panes::room(pane).map(|size| size[1]));
    let area = TextArea::new(after)
        .plain()
        .auto_grow(1, grows_to)
        .width(None)
        .label(of.spoken.clone())
        .placeholder(of.field.clone());
    let area = super::composer::bind(area, s.id(), pane, of.chat, None, of.shown.clone());
    let words = match &at {
        Some(at) => {
            let area = mentions::watch(area, at.clone());
            mentions::chips(s, after, area).build(&s.kit)
        }
        None => {
            let edited = of.chat.owned();
            area.on_change(move |s: &mut App, tx| {
                super::composer::keep_draft(s, tx.window_key(), edited.as_ref());
            })
            .build(&s.kit)
        }
    };
    let (attach, mac) = (of.attach.clone(), cfg!(target_os = "macos"));
    let attach = row()
        .key("attach")
        .role("button")
        .label(alfonso_core::panes::chat_files::ATTACH)
        .help(alfonso_core::panes::chat_files::attach_tip(mac))
        .focusable(true)
        .on_press(move |s: &mut App, tx: &mut Tx| attach(s, tx))
        .size(28., 28.)
        .center()
        .radius(8.)
        .hover(c.hover)
        .child(icon(&icons::PAPERCLIP, 16., c.ink_3));
    let tray = super::composer::tray(s, pane, of.chat, of.draft, &of.shown);
    let buttons = composer_buttons(s, at.as_ref(), &of);
    // A voice message records in place of the box's words, and its
    // microphone stands beside Send.
    let under = row()
        .w_full()
        .h(44.)
        .gap(S2)
        .center_y()
        .pl(S6)
        .pr(7.)
        .children(of.look.takes_files.then_some(attach))
        .children(of.under)
        .child(el().key(COMPOSER_GAP).min_w(COMPOSER_GAP_LEAST).grow(1.))
        .children(
            of.voice
                .then(|| crate::voice::microphone(s, &of.spot, 28.))
                .flatten(),
        )
        .child(buttons);
    let card = col()
        .key(prompt_key(pane))
        .w_full()
        .radius(16.)
        .fill(c.surface)
        .border(
            1.,
            if of.file_over {
                s.palette.ink
            } else {
                c.line_strong
            },
        )
        .border_layout()
        // A ring shows round the box only when the keyboard brought focus
        // into it, as round every other field; a click shows only the caret.
        .focus_visible_within_ring(2., 0., s.palette.control_ring)
        .shadow(1., 3., c.shadow.alpha(0.05))
        .on_drop_hover(of.file_hover)
        .on_drop_files(of.file_drop)
        .on_key_preview(move |s: &mut App, ev, tx| {
            super::composer::quote_key(s, pane, quotes_of.as_ref(), ev, tx)
        })
        // Keep the text editor at the same position in the tree when a
        // request arrives, is answered in another window or expires.
        .child(
            col()
                .key("prompt-approval-slot")
                .w_full()
                .children(approval),
        )
        .children(of.tray)
        .children(tray.map(|tray| tray.px(14.)))
        .child(
            el().key("prompt-words")
                .w_full()
                .px(14.)
                .pt(if of.draft.quotes.is_empty() { S12 } else { 0. })
                .pb(S4)
                .child(match crate::voice::strip(s, &of.spot) {
                    Some(strip) => strip,
                    None => match at {
                        Some(at) => mentions::field(el().w_full(), at),
                        None => el()
                            .w_full()
                            .key(super::composer::chat_words_key(pane, of.chat)),
                    }
                    .child(words),
                }),
        )
        .child(under);
    col()
        .w_full()
        .children(of.wake_note.map(|note| {
            super::files::words(note, 12., crate::ui::REGULAR, c.ink_3)
                .key("chat-sleep-note")
                .min_w(0.)
                .w_full()
                .px(14.)
                .pb(S6)
                .wrap_anywhere()
        }))
        .child(card)
        .children(of.notes.into_iter().map(|(key, words, ink)| {
            super::files::words(words, 12., crate::ui::REGULAR, ink)
                .key(key)
                .min_w(0.)
                .w_full()
                .px(14.)
                .pt(S6)
                .wrap_anywhere()
        }))
}

/// What Magic Context's summarizer is doing on the chat's older messages, in
/// the message box's bottom row after the model, while it runs, waits or is
/// paused: its mark and a few words. The row has little room, so these
/// words give way first, ending in an ellipsis, before the model's name
/// does; the whole sentence is their spoken label and their tooltip, so
/// nothing is lost when they are cut. They go when the summarizer has
/// nothing going on. They stand outside the list of the chat's rows, which
/// is built again only when the chat itself changes.
fn summarizer_line(s: &App, agent: &Agent, c: &Tones) -> Option<El> {
    use alfonso_core::panes::context::summarizer::{Tone, box_line, chat_line, stands_in_chat};

    let session = s.data.runners.context_ref(s.data.chat_of(&agent.id)?)?;
    let read = s
        .data
        .summarizer(&session)?
        .as_ref()
        .ok()
        .filter(|read| stands_in_chat(read))?;
    let (now, zone) = (s.fleet_model().now, s.zone());
    let scene = *s.data.sample_context_commands;
    let short = box_line(read, now, zone, scene)?;
    let whole = chat_line(read, now, zone, scene)?;
    let (glyph, ink) = crate::panes::context::summarizer_mark(short.tone, &s.palette);
    let words_ink = if short.tone == Tone::Run {
        c.ink_3
    } else {
        s.palette.in_words(ink)
    };
    Some(
        row()
            .key(SUMMARIZER_KEY)
            // Narrows down to its mark alone, so the mark never runs into
            // what follows it.
            .min_w(S10 + SUMMARIZER_MARK + S6)
            // A row's overflow is taken from its parts in proportion to
            // each one's factor times its width. Against the model's 1, the
            // model loses less than a tenth of a point while these words
            // narrow to nothing, too little to cut its name, so its name is
            // cut only once these words are gone.
            .shrink_by(10_000.)
            .center_y()
            .gap(S6)
            // With the row's gap, keeps 12 points between the model's or
            // the plan mark's hover fill and this mark.
            .pl(S10)
            .role("label")
            .label(whole.words.clone())
            .help(whole.words)
            .child(
                icon(glyph, SUMMARIZER_MARK, ink)
                    .key(SUMMARIZER_MARK_KEY)
                    .a11y_hidden(),
            )
            .child(
                text(short.words)
                    .key(SUMMARIZER_WORDS_KEY)
                    .font(scale::TEXT)
                    .color(words_ink)
                    .truncate()
                    .min_w(0.)
                    .shrink()
                    .a11y_hidden(),
            ),
    )
}

/// The side of the summarizer's mark in the message box, in points.
const SUMMARIZER_MARK: f32 = 13.;

/// The keys of the summarizer's line in the message box, its mark and its
/// words.
const SUMMARIZER_KEY: &str = "chat-summarizer";
const SUMMARIZER_MARK_KEY: &str = "chat-summarizer-mark";
const SUMMARIZER_WORDS_KEY: &str = "chat-summarizer-words";

/// What a message box says of a Fonso the person put to sleep, by its name.
pub(crate) fn wake_note(name: &str) -> String {
    format!("{name} is asleep. Sending a message wakes it.")
}

/// Says once, under the message box, why the controls that act on an
/// Alfonso read from another computer are left out.
pub(crate) fn away_line(s: &App, agent: &Agent) -> Option<String> {
    s.data.waiting_to_write(&agent.id).then(|| {
        alfonso_core::wire::bindings::read_elsewhere_line(
            &agent.name,
            s.data.holder_name(&agent.id).as_deref(),
        )
    })
}

/// The side of the round controls at the message box's end, in points.
const COMPOSER_CONTROL: f32 = 30.;

/// The controls at the message box's end. Its last place holds one of two:
/// Stop while the Alfonso's turn can be stopped and the box is empty, and
/// otherwise Send, which a draft brings back. While the turn runs and can
/// take words in, Send adds the draft to that turn, and a clock before it
/// sends the draft once the turn has ended.
fn composer_buttons(
    s: &InWindow,
    at: Option<&crate::composer_mentions::BoxAt>,
    of: &MessageBox,
) -> El {
    let p = &s.palette;
    let look = of.look;
    let stop = &look.stop;
    let away = of.away;
    let waits = of.waits_for_file && !look.draft_only;
    let is_off = look.draft_only || waits;
    let drafted = of.drafted && !is_off;
    let steers = look.steers;
    let takes_steer = look.takes_steer;
    let menu_open = at.is_some_and(|at| {
        crate::composer_mentions::is_open(s, s.id(), at) || super::slash::is_open(s, s.id(), at)
    });
    let (mac, keys) = (cfg!(target_os = "macos"), s.input.keys());
    let press = |act: &Act| {
        let act = act.clone();
        move |s: &mut App, tx: &mut Tx| act(s, tx)
    };
    let buttons = row()
        .key("composer-buttons")
        .gap(S8)
        .center_y()
        .children(stop.hint.filter(|_| !away).map(|hint| {
            super::files::words(hint, 12., crate::ui::REGULAR, p.ink_3)
                .key("stop-hint")
                .nowrap()
        }))
        // Keep the room for the clock when this chat can steer, so a run
        // starting doesn't narrow the box while the person is typing.
        .children(of.send_after.as_ref().filter(|_| takes_steer).map(|after| {
            if steers && drafted {
                let clock = row()
                    .key("send-after-turn")
                    .role("button")
                    .label("Send after this turn")
                    .help(alfonso_core::input::queue_help(mac, keys))
                    .focusable(true)
                    .preserve_focus_on_press(menu_open)
                    .size(COMPOSER_CONTROL, COMPOSER_CONTROL)
                    .center()
                    .radius(COMPOSER_CONTROL / 2.)
                    .border(1., p.rule)
                    .border_layout()
                    .cursor(Cursor::Pointer)
                    .hover(p.sheet_2)
                    .child(icon(&icons::CLOCK, 16., p.ink_2));
                row()
                    .key(after.0.clone())
                    .child(crate::ui::pressable(clock, press(&after.1)))
            } else {
                el().size(COMPOSER_CONTROL, COMPOSER_CONTROL)
            }
        }));
    let trailing = if let Some(held) = stop.interrupting.filter(|_| !away) {
        interrupt_control(s, held)
    } else if let Some(control) = stop.control.filter(|_| !away) {
        stop_control(s, of, control, stop.progress)
    } else {
        let send = row()
            .key(of.send_key)
            .role("button")
            .label(if waits {
                WAITING_FOR_FILE
            } else if steers {
                "Add to this turn"
            } else {
                "Send"
            })
            .help(if look.draft_only {
                crate::state::chat_writes::NOT_READY.to_owned()
            } else if waits {
                WAITING_FOR_FILE.to_owned()
            } else if steers {
                alfonso_core::input::steer_help(mac, keys)
            } else {
                alfonso_core::input::send_help(mac, keys)
            })
            .focusable(!is_off)
            .disabled(is_off)
            .preserve_focus_on_press(menu_open)
            .on_press(press(&of.send.1))
            .size(COMPOSER_CONTROL, COMPOSER_CONTROL)
            .center()
            .radius(COMPOSER_CONTROL / 2.)
            .fill(if drafted { p.main_fill } else { p.sheet_3 })
            .child(icon(
                &icons::ARROW_UP,
                16.,
                if drafted { p.main_ink } else { p.ink_4 },
            ));
        row().key(of.send.0.clone()).child(send)
    };
    buttons.child(trailing)
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct DrawnSend {
    revision: Option<u64>,
    destination: crate::source::reach::ChatDestination,
    wake: bool,
}

impl DrawnSend {
    fn of(s: &App, agent: &str, wake: bool) -> Self {
        Self {
            revision: s.composer(agent).map(|chat| chat.draft.revision()),
            destination: crate::source::reach::ChatDestination::of(&s.data, agent),
            wake,
        }
    }

    // On release, the UI framework calls the current handler at the path
    // where the press began. If a redraw changes the draft or destination,
    // change the parent path so the old click misses the replacement.
    // Keep the button's own key stable for keyboard focus.
    fn key(&self, action: &str, pane: u64, agent: &str) -> String {
        use std::hash::{Hash as _, Hasher as _};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        (self, action, pane, agent).hash(&mut hasher);
        format!("{action}-for-{:x}", hasher.finish())
    }
}

/// What a press on Send (`steer`) or on the clock (not `steer`) does: sends
/// the draft as a press of `control`, if the app's check of the presses
/// that act for the person lets it through (`App::chat_send_bound`), and closes
/// the names or commands list of the box at `at` once the message has gone.
fn send_from_button(
    at: crate::composer_mentions::BoxAt,
    agent: String,
    pane: u64,
    control: &'static str,
    steer: bool,
    shown: DrawnSend,
) -> impl Fn(&mut App, &mut Tx) + Clone + 'static {
    move |s, tx| {
        // The app can receive a new chat destination before the next
        // redraw. In that case the old button still owns this click.
        if shown != DrawnSend::of(s, &agent, s.person_sleeping(&agent)) {
            return;
        }
        if super::slash::unknown_context_command(s, &agent)
            && super::slash::submit(s, pane, ChatRef::Agent(&agent), tx)
        {
            return;
        }
        let at = at.clone();
        s.chat_send_bound(
            &agent,
            steer,
            (control, pane),
            (shown.wake, &shown.destination.at),
            tx,
            move |s, tx| {
                crate::composer_mentions::blurred(s, tx.window_key(), &at);
                super::slash::blurred(s, tx.window_key(), &at);
            },
        );
    }
}

/// Stop, as a square on a disc. It acts only once it has been held for a
/// while, so a slip of the pointer never ends a turn; the hold grows a
/// second disc behind the square. An unanswered stop leaves the square
/// dimmed in the same place, and takes no press.
fn stop_control(s: &App, of: &MessageBox, control: StopControl, progress: Option<f32>) -> El {
    let p = &s.palette;
    let button = crate::ui::hold_disc(
        p,
        of.stop_key,
        COMPOSER_CONTROL,
        progress,
        if control.accepts_press() {
            p.ink_2
        } else {
            p.ink_4
        },
    )
    .role("button")
    .label(control.label())
    .help(STOP_TOOLTIP);
    if !control.accepts_press() {
        return button.disabled(true);
    }
    let hold = (of.stop)();
    let drag = hold.drag;
    let button = button
        .cursor(Cursor::Pointer)
        .on_drag(move |s: &mut App, event, tx| drag(s, event, tx));
    match hold.keyboard {
        Some(keys) => button
            .focusable(true)
            .on_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| keys(s, ev, tx)),
        None => button,
    }
}

/// What a hold on Stop does in the chat of `agent`, by the pointer.
fn stop_hold(s: &App, agent: &str) -> StopHold {
    let agent = agent.to_owned();
    let shown = s.data.chat_at(&agent);
    let look = s.chat_look(&agent);
    let run = look.and_then(|look| look.stop.run.clone());
    StopHold {
        drag: Rc::new(move |s, drag, tx| match drag.phase {
            Phase::Down => s.stop_down(&agent, &shown, run.as_deref(), drag.clicks, tx),
            Phase::Up => s.stop_up(&agent, tx),
            Phase::Move => {}
        }),
        keyboard: None,
    }
}

/// Stop's look in Send's place while a key set to Interrupt is held: the
/// same disc, growing as the key is held. The key does the work, so the
/// disc takes no press of its own, and tells a screen reader how far the
/// hold has come.
fn interrupt_control(s: &App, held: f32) -> El {
    crate::ui::hold_disc(
        &s.palette,
        "interrupt",
        COMPOSER_CONTROL,
        Some(held),
        s.palette.ink_2,
    )
    .role("progressbar")
    .label(alfonso_core::wire::stop::INTERRUPT_LABEL)
    .range_value(f64::from(held), 0., 1.)
}

/// The model that answers, with its provider before it, quieter, and its
/// reasoning effort after it. What the runner holds wins over the chat's own
/// report and the fleet's last one, so a change shows here as soon as the
/// runner answers it. While a fallback round stands in for that model, the
/// line names the model answering instead ([`super::fallback`]).
fn model(
    s: &App,
    pane: u64,
    agent: &Agent,
    fallback: Option<&super::fallback::Shown>,
    c: &Tones,
) -> Option<El> {
    use alfonso_core::panes::model_dialog as rules;
    let (named, hosted) = named_model(s, agent)?;
    // The model of an Alfonso read from another computer is chosen there.
    let opens = hosted && !s.data.says_no_link(&agent.id);
    if let Some(fallback) = fallback {
        return Some(super::fallback::line(pane, agent, fallback, opens, c));
    }
    let line = model_label(named, c).help(rules::chat_hint(hosted));
    // The model of an Alfonso read from another computer is chosen there.
    Some(if opens {
        let id = agent.id.clone();
        model_button(line, c, move |s, tx| crate::dialog::model::open(s, &id, tx))
    } else {
        line
    })
}

/// The line [`model_label`] draws as the button that opens the model picker,
/// for a chat whose model can be changed from here. The keyboard stays where
/// the person was writing when it is pressed.
pub(super) fn model_button(line: El, c: &Tones, open: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    line.role("button")
        .label(alfonso_core::panes::model_dialog::CHAT_LABEL)
        .focusable(true)
        .keyboard_focus_only()
        .preserve_focus_on_press(true)
        .press_on_return()
        .cursor(rune::Cursor::Pointer)
        .hover(c.hover)
        .child(icon(&icons::CHEVRON_UP, 12., c.ink_4))
        .on_press(open)
}

/// The model `named` in the message box's bottom row: its provider's mark
/// and name, quieter, then the model with its reasoning effort.
pub(super) fn model_label(named: alfonso_core::panes::model_dialog::ChatModel, c: &Tones) -> El {
    row()
        .key("model")
        .h(28.)
        .min_w(0.)
        .shrink()
        .gap(S6)
        .center_y()
        .radius(RADIUS_CARD)
        .px(S8)
        .children(named.mark.map(|mark| model_mark(mark, c.ink_3)))
        .children(named.provider.map(|provider| {
            text(provider)
                .key("model-provider")
                .font(scale::TEXT)
                .color(c.ink_3)
                .nowrap()
        }))
        .child(
            text(named.words)
                .key("model-words")
                .font(TextStyle::new(12., 500.).lh(16.))
                .color(c.ink_2)
                .truncate()
                .min_w(0.)
                .shrink(),
        )
}

/// A quiet mark after the model while the person can still choose when
/// to apply a plan. A press opens what changed. An Alfonso a paired
/// computer holds shows the plan that computer reports, applied there.
fn plan_mark(s: &App, agent: &Agent, c: &Tones) -> Option<El> {
    use alfonso_core::panes::plan_change as rules;
    let plan = s.data.plan_offered(agent)?;
    let id = agent.id.clone();
    let drawn = crate::dialog::plan_change::Drawn::of(s, &id, plan);
    Some(
        row()
            .key("plan-mark")
            .h(CONTROL_REGULAR)
            .min_w(0.)
            .shrink()
            .ml(4.)
            .gap(S6)
            .center_y()
            .radius(8.)
            .px(S8)
            .role("button")
            .label(rules::mark_label(plan))
            .focusable(true)
            .keyboard_focus_only()
            .preserve_focus_on_press(true)
            .press_on_return()
            .cursor(rune::Cursor::Pointer)
            .hover(c.hover)
            .child(
                el().size(7., 7.)
                    .radius(3.5)
                    .fill(s.palette.info)
                    .a11y_hidden(),
            )
            .child(
                text(rules::MARK)
                    .font(TextStyle::new(12., 500.).lh(16.))
                    .color(c.ink_2)
                    .nowrap(),
            )
            .children(rules::mark_note(plan).map(|note| {
                text(format!("\u{b7} {note}"))
                    .font(scale::TEXT)
                    .color(c.ink_3)
                    .nowrap()
                    .min_w(0.)
                    .shrink()
                    .truncate()
            }))
            .on_press(move |s: &mut App, tx: &mut Tx| {
                crate::dialog::plan_change::open_drawn(s, &id, &drawn, tx)
            }),
    )
}

pub(super) fn named_model(
    s: &App,
    agent: &Agent,
) -> Option<(alfonso_core::panes::model_dialog::ChatModel, bool)> {
    use alfonso_core::panes::model_dialog as rules;
    let (hosted, reader) = s.data.chat_model_inputs(&agent.id);
    let named = rules::chat_model(hosted, reader.as_ref(), &agent.model, &s.data.model_names)?;
    Some((named, hosted.is_some()))
}

pub(super) fn model_picker(s: &App, which: impl Which, pane: u64, agent: &str) -> bool {
    !s.data.out_of_hand(agent)
        && s.has_chat_composer(agent)
        && s.chat_reader(which, pane, agent)
            .is_some_and(|chat| chat.any)
        && s.data
            .details_of(agent)
            .and_then(|details| details.head.as_ref())
            .is_some_and(|(_, selection)| !selection.model.is_empty())
}

pub(super) fn model_mark(mark: alfonso_core::panes::model_dialog::ProviderMark, ink: Color) -> El {
    // The 12-point provider letters are about 9 points tall in the app's font.
    const SIDE: f32 = 12.;
    let drawn = if let Some(glyph) = crate::provider_marks::mark(&mark.id) {
        icon(glyph, SIDE, ink)
    } else {
        row()
            .size(SIDE, SIDE)
            .center()
            .radius(SIDE / 2.)
            .border(SIDE * (1.2 / 16.), ink)
            .border_layout()
            .child(
                text(mark.letter)
                    .font(TextStyle::new(SIDE * 0.6, crate::ui::BOLD).lh(SIDE))
                    .color(ink)
                    .nowrap(),
            )
    };
    drawn.key("model-mark").a11y_hidden()
}

#[cfg(test)]
#[path = "pane/virtual_tests.rs"]
mod virtual_tests;

#[cfg(test)]
#[path = "pane/steps_tests.rs"]
mod steps_tests;

#[cfg(test)]
#[path = "pane/summarizer_tests.rs"]
mod summarizer_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::sample;

    /// A chat with one pane that shows it, which the tests read and press.
    struct InPane {
        chat: Chat,
        pane: PaneChat,
    }

    impl std::ops::Deref for InPane {
        type Target = PaneChat;

        fn deref(&self) -> &PaneChat {
            &self.pane
        }
    }

    impl std::ops::DerefMut for InPane {
        fn deref_mut(&mut self) -> &mut PaneChat {
            &mut self.pane
        }
    }

    impl InPane {
        /// The pane takes the chat as it is now, as at every poll.
        fn follow(&mut self) {
            let (level, width) = (self.pane.level, self.pane.width);
            let detail = ResolvedDetail { level, width };
            self.pane.sync(&self.chat, detail, level.view());
        }
    }

    fn whole(level: Level) -> InPane {
        let chat = Chat::from_sample(sample::named("whole").unwrap(), level);
        let detail = ResolvedDetail {
            level,
            ..ResolvedDetail::default()
        };
        let pane = PaneChat::new("a".into(), detail, level.view());
        let mut shown = InPane { chat, pane };
        shown.follow();
        shown
    }

    /// A press on the line of the stretch `key`.
    fn press(chat: &mut InPane, key: &str) {
        chat.pane
            .edit_with_own_parts(|pane, parts| pane.toggle_stretch(key, parts));
    }

    fn stretches(chat: &PaneChat) -> Vec<(&str, bool)> {
        chat.drawn_rows()
            .filter_map(|row| match &row.what {
                What::Line { open, .. } => Some((&*row.key, *open)),
                _ => None,
            })
            .collect()
    }

    /// Two chats on one page both end in a row named `end`, and one chat can
    /// show in two panes. Rune keeps a built row under its name alone, so
    /// the name has to tell those rows apart, or the later one is built
    /// again every time and never kept.
    #[test]
    fn a_rows_kept_name_tells_two_panes_and_two_readers_apart() {
        let chat = whole(Level::Activity);
        let last = &*chat.list.rows().last().expect("the chat has rows").name;
        assert_eq!(last, "end", "every chat's last row");
        let (one, two) = (Subject::Alfonso("a".into()), Subject::Alfonso("b".into()));
        assert_ne!(row_memo_id(2, &one, last), row_memo_id(3, &two, last));
        assert_ne!(row_memo_id(2, &one, last), row_memo_id(3, &one, last));
        // A pane that steps between two runs' transcripts.
        let run = |key: &str| Subject::Run {
            key: key.into(),
            speaker: crate::chat::subject::Speaker {
                agent: None,
                runner: "Model Runner".into(),
                workload: None,
            },
        };
        let (first, second) = (run("r1"), run("r2"));
        assert_ne!(row_memo_id(2, &first, last), row_memo_id(2, &second, last));
        // And the name is the same from one frame to the next.
        assert_eq!(row_memo_id(2, &one, last), row_memo_id(2, &one, last));
    }

    // A press on a stretch's line opens it, a second press shuts it, and
    // each press gives the list new rows to draw.
    #[test]
    fn a_press_on_a_stretchs_line_opens_it_and_a_second_shuts_it() {
        let mut chat = whole(Level::Activity);
        let (first, open) = stretches(&chat)[0];
        let first = first.to_string();
        assert!(!open);
        let before = (chat.list.len(), chat.list.order());
        press(&mut chat, &first);
        assert_eq!(stretches(&chat)[0], (first.as_str(), true));
        assert!(chat.list.len() > before.0);
        assert!(chat.list.order() > before.1);
        press(&mut chat, &first);
        assert_eq!(stretches(&chat)[0], (first.as_str(), false));
        assert_eq!(chat.list.len(), before.0);
    }

    // What the person opened at one level doesn't carry to another: a
    // level says how each stretch stands.
    #[test]
    fn picking_a_level_forgets_what_was_opened() {
        let mut chat = whole(Level::Activity);
        let first = stretches(&chat)[0].0.to_string();
        press(&mut chat, &first);
        chat.pick(Level::Work);
        chat.pick(Level::Activity);
        assert_eq!(stretches(&chat)[0], (first.as_str(), false));
    }
}
